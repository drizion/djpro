//! Relatório opcional de erros e avisos (Sentry, plano gratuito).
//!
//! Regras (docs/ARQUITETURA.md, "Telemetria"):
//! - só vai para a rede o que o próprio app registra em nível `ERROR` ou `WARN` (e pânicos),
//!   nunca uso, telas visitadas ou conteúdo da biblioteca;
//! - **só com o consentimento** do DJ (pergunta na primeira abertura, ajustável em Ajustes) e só
//!   se o build tiver um DSN (`DJPRO_SENTRY_DSN` na compilação; sem ele a telemetria nem existe);
//! - tudo passa por [`scrub`] antes de sair: caminhos de arquivo, nomes de pasta e de usuário
//!   são trocados por `<caminho>`; o nome da máquina e o usuário nunca são enviados;
//! - o que ajuda a achar problemas por plataforma: versão do app, SO e versão, arquitetura e versão
//!   do `WebView`.
//!
//! A escolha fica em `telemetria.json`, na pasta de configuração do app (não na área de trabalho,
//! porque vale para o programa todo e é lida antes de qualquer área abrir).

#![allow(clippy::needless_pass_by_value)]

use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::{IpcError, IpcResult};

/// DSN do projeto no Sentry, definido na compilação (segredo de CI; vazio em builds locais).
const DSN: Option<&str> = option_env!("DJPRO_SENTRY_DSN");

/// Teto de eventos por execução: um laço que gera avisos não pode estourar a cota gratuita.
const MAX_EVENTS_PER_RUN: usize = 40;

static GUARD: Mutex<Option<sentry::ClientInitGuard>> = Mutex::new(None);
static SENT: AtomicUsize = AtomicUsize::new(0);
static SEEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Escolha do DJ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Consent {
    /// Ainda não respondeu (conta como desligado).
    #[default]
    Unset,
    On,
    Off,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Stored {
    consent: Consent,
}

/// Estado mostrado em Ajustes e na primeira abertura.
#[derive(Debug, Serialize)]
pub(crate) struct TelemetryState {
    /// O build tem um destino para os relatórios? Sem isso a opção nem aparece.
    available: bool,
    consent: Consent,
}

fn file(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("telemetria.json"))
}

fn read(app: &AppHandle) -> Consent {
    file(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Stored>(&s).ok())
        .map_or(Consent::Unset, |s| s.consent)
}

fn write(app: &AppHandle, consent: Consent) {
    let Some(path) = file(app) else { return };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match serde_json::to_string(&Stored { consent }) {
        Ok(json) => {
            if let Err(e) = fs::write(&path, json) {
                tracing::debug!(error = %e, "não foi possível guardar a escolha de telemetria");
            }
        }
        Err(e) => tracing::debug!(error = %e, "falha ao serializar a escolha de telemetria"),
    }
}

/// Camada do `tracing` que encaminha `ERROR` e `WARN` ao Sentry. Sem cliente ligado ela não faz
/// nada, então pode ficar sempre instalada.
pub(crate) fn layer<S>() -> impl tracing_subscriber::Layer<S>
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    use tracing_subscriber::Layer as _;
    // O plugin de atualização registra `ERROR` quando não há internet ou release publicada: isso é
    // normal no computador do DJ e não deve virar relatório (o `updater.rs` já trata o caso).
    sentry::integrations::tracing::ErrorLayer::new().with_filter(
        tracing_subscriber::filter::filter_fn(|meta| {
            *meta.level() <= tracing::Level::WARN
                && !meta.target().starts_with("tauri_plugin_updater")
        }),
    )
}

/// Liga ou desliga o envio. Ligar cria o cliente; desligar descarta (e esvazia a fila).
fn apply(app: &AppHandle, enabled: bool) {
    let mut guard = GUARD.lock().unwrap_or_else(PoisonError::into_inner);
    if !enabled {
        *guard = None;
        return;
    }
    if guard.is_some() {
        return;
    }
    let Some(dsn) = DSN.filter(|d| !d.is_empty()) else {
        return;
    };
    let mut options = sentry::ClientOptions::default();
    options.release = Some(format!("djpro@{}", env!("CARGO_PKG_VERSION")).into());
    options.environment = Some(
        if cfg!(debug_assertions) {
            "desenvolvimento"
        } else {
            "producao"
        }
        .into(),
    );
    options.send_default_pii = false;
    options.server_name = None;
    options.attach_stacktrace = true;
    options.max_breadcrumbs = 0;
    options.before_send = Some(std::sync::Arc::new(before_send));
    let client = sentry::init((dsn, options));
    sentry::configure_scope(|scope| {
        scope.set_tag("os", std::env::consts::OS);
        scope.set_tag("arch", std::env::consts::ARCH);
        if let Ok(v) = tauri::webview_version() {
            scope.set_tag("webview", v);
        }
        scope.set_tag("app_version", env!("CARGO_PKG_VERSION"));
    });
    let _ = app; // reservado: contexto extra por janela, se um dia precisar.
    *guard = Some(client);
}

/// Aplica a escolha guardada. Chamado ao iniciar o app.
pub(crate) fn init(app: &AppHandle) {
    if read(app) == Consent::On {
        apply(app, true);
    }
}

fn before_send(
    mut event: sentry::protocol::Event<'static>,
) -> Option<sentry::protocol::Event<'static>> {
    // Cota: no máximo N eventos por execução e uma vez cada mensagem distinta.
    let key = event
        .message
        .clone()
        .or_else(|| event.logentry.as_ref().map(|l| l.message.clone()))
        .or_else(|| {
            event
                .exception
                .values
                .first()
                .map(|e| format!("{:?}:{:?}", e.ty, e.value))
        })
        .unwrap_or_default();
    let key = scrub(&key);
    {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        if !seen.get_or_insert_with(HashSet::new).insert(key) {
            return None;
        }
    }
    if SENT.fetch_add(1, Ordering::Relaxed) >= MAX_EVENTS_PER_RUN {
        return None;
    }

    clean_event(&mut event);
    Some(event)
}

/// Tira do evento tudo o que identifica o DJ, a máquina ou a biblioteca. Mexe em **todos** os
/// campos do evento que aceitam texto livre: a camada do `tracing` e o SDK preenchem threads,
/// módulos e imagens de depuração além da exceção, e ali ficam caminhos como
/// `C:\Users\<usuário>\AppData\...\djpro-app.exe`.
fn clean_event(event: &mut sentry::protocol::Event<'static>) {
    use sentry::protocol::{Context, DebugImage};

    event.user = None;
    event.server_name = None;
    event.request = None;
    event.breadcrumbs.values.clear();
    for text in [
        &mut event.message,
        &mut event.culprit,
        &mut event.transaction,
    ]
    .into_iter()
    .flatten()
    {
        *text = scrub(text);
    }
    if let Some(l) = event.logentry.as_mut() {
        l.message = scrub(&l.message);
        for p in &mut l.params {
            if let Some(s) = p.as_str() {
                *p = scrub(s).into();
            }
        }
    }
    for ex in &mut event.exception.values {
        if let Some(v) = ex.value.as_mut() {
            *v = scrub(v);
        }
        if let Some(m) = ex.module.as_mut() {
            *m = scrub(m);
        }
        if let Some(mech) = ex.mechanism.as_mut() {
            if let Some(d) = mech.description.as_mut() {
                *d = scrub(d);
            }
            mech.data.values_mut().for_each(scrub_value);
        }
        scrub_stacktrace(ex.stacktrace.as_mut());
        scrub_stacktrace(ex.raw_stacktrace.as_mut());
    }
    scrub_stacktrace(event.stacktrace.as_mut());
    for th in &mut event.threads.values {
        if let Some(n) = th.name.as_mut() {
            *n = scrub(n);
        }
        scrub_stacktrace(th.stacktrace.as_mut());
        scrub_stacktrace(th.raw_stacktrace.as_mut());
    }
    // Bibliotecas carregadas (para simbolizar): só o nome do arquivo, sem a pasta do usuário.
    for image in &mut event.debug_meta.to_mut().images {
        match image {
            DebugImage::Apple(i) => i.name = file_name_only(&i.name),
            DebugImage::Symbolic(i) => {
                i.name = file_name_only(&i.name);
                i.debug_file = i.debug_file.take().map(|f| file_name_only(&f));
            }
            DebugImage::Wasm(i) => {
                i.name = file_name_only(&i.name);
                i.code_file = file_name_only(&i.code_file);
                i.debug_file = i.debug_file.take().map(|f| file_name_only(&f));
            }
            DebugImage::Proguard(_) => {}
        }
    }
    for v in event.modules.values_mut() {
        *v = scrub(v);
    }
    // Nome do dispositivo e do usuário do SO não saem.
    event.contexts.remove("device");
    // Os campos do `tracing` (ex.: `file = ...`) viram contexto, extras e etiquetas: tudo passa
    // pelo filtro de caminhos.
    for ctx in event.contexts.values_mut() {
        if let Context::Other(map) = ctx {
            for v in map.values_mut() {
                scrub_value(v);
            }
        }
    }
    for v in event.extra.values_mut() {
        scrub_value(v);
    }
    for v in event.tags.values_mut() {
        *v = scrub(v);
    }
}

/// Só o nome do arquivo, sem a pasta (`C:\Users\ana\AppData\...\djpro-app.exe` → `djpro-app.exe`).
fn file_name_only(path: &str) -> String {
    scrub(path.rsplit(['\\', '/']).next().unwrap_or(path))
}

/// Limpa os frames de uma pilha: sem caminho completo, código-fonte nem variáveis; o pacote e o
/// arquivo ficam só com o nome.
fn scrub_stacktrace(stacktrace: Option<&mut sentry::protocol::Stacktrace>) {
    let Some(st) = stacktrace else { return };
    for f in &mut st.frames {
        // Sem o caminho da máquina de quem compilou nem dos arquivos do usuário.
        f.abs_path = None;
        f.pre_context.clear();
        f.post_context.clear();
        f.context_line = None;
        f.vars.clear();
        for text in [&mut f.package, &mut f.filename].into_iter().flatten() {
            *text = file_name_only(text);
        }
        for text in [&mut f.function, &mut f.symbol, &mut f.module]
            .into_iter()
            .flatten()
        {
            *text = scrub(text);
        }
    }
}

/// Aplica [`scrub`] a todo texto dentro de um valor JSON.
fn scrub_value(v: &mut sentry::protocol::Value) {
    use sentry::protocol::Value;
    match v {
        Value::String(s) => *s = scrub(s),
        Value::Array(a) => a.iter_mut().for_each(scrub_value),
        Value::Object(o) => o.values_mut().for_each(scrub_value),
        _ => {}
    }
}

/// Extensões que costumam fechar um caminho de arquivo (música, capa, biblioteca, listas).
const EXTENSIONS: [&str; 26] = [
    ".mp3", ".wav", ".flac", ".aiff", ".aif", ".m4a", ".m4b", ".mp4", ".ogg", ".opus", ".aac",
    ".wma", ".alac", ".ape", ".wv", ".jpg", ".jpeg", ".png", ".m3u", ".m3u8", ".xml", ".nml",
    ".json", ".djpro", ".db", ".sqlite",
];

/// O texto termina numa extensão conhecida?
fn ends_with_extension(text: &str) -> bool {
    let lower = text.to_lowercase();
    EXTENSIONS.iter().any(|e| lower.ends_with(e))
}

/// Há, na mesma linha, uma extensão conhecida mais adiante? Se há, um espaço depois de `,`, `)` ou
/// `.` ainda é parte do nome do arquivo ("Artista, Outro - Faixa (DJ X).mp3").
fn extension_ahead(rest: &[char]) -> bool {
    let line: String = rest
        .iter()
        .take_while(|c| !matches!(c, '\n' | '\r' | '"'))
        .collect::<String>()
        .to_lowercase();
    EXTENSIONS.iter().any(|e| {
        line.match_indices(e).any(|(pos, _)| {
            line[pos + e.len()..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric())
        })
    })
}

/// Fim (exclusivo) de um caminho que começa logo depois de uma aspa de abertura, se a de
/// fechamento existe na mesma linha. Dentro das aspas vale tudo: nome de arquivo tem vírgula,
/// parêntese e apóstrofo. A aspa simples ou crase só fecha se não for seguida de letra ou número
/// (senão é o apóstrofo de "MC's").
fn quoted_end(chars: &[char], start: usize, quote: char) -> Option<usize> {
    for (j, &c) in chars.iter().enumerate().skip(start) {
        if matches!(c, '\n' | '\r') {
            return None;
        }
        if c == quote {
            let strict = quote == '"';
            if strict || chars.get(j + 1).is_none_or(|n| !n.is_alphanumeric()) {
                return Some(j);
            }
        }
    }
    None
}

/// Fim (exclusivo) de um caminho sem aspas. Na dúvida, o caminho é mais longo: é melhor esconder
/// uma palavra a mais do que deixar sobrar um pedaço de nome de música.
fn unquoted_end(chars: &[char], start: usize) -> usize {
    let mut j = start;
    while j < chars.len() {
        let c = chars[j];
        let apostrophe_in_name = c == '\'' && chars.get(j + 1).is_some_and(|n| n.is_alphanumeric());
        if matches!(c, '"' | '\n' | '\r' | '<' | '>' | '|' | '`')
            || (c == '\'' && !apostrophe_in_name)
        {
            break;
        }
        if c.is_whitespace() {
            let so_far: String = chars[start..j].iter().collect();
            if so_far.ends_with(':') {
                // Os dois pontos já são da mensagem que vem depois do caminho.
                return j - 1;
            }
            if ends_with_extension(&so_far) {
                break;
            }
            if so_far.ends_with([',', ';', ')', '.']) && !extension_ahead(&chars[j..]) {
                break;
            }
        }
        j += 1;
    }
    j
}

/// Troca caminhos de arquivo por `<caminho>`.
///
/// Reconhece `C:\…`, `C:/…`, `\\servidor\…` e `/pasta/…` (com ao menos dois níveis). Entre aspas, o
/// caminho vai até a aspa que fecha, seja qual for o nome do arquivo. Sem aspas, termina numa
/// extensão conhecida, em `:` ou onde o texto muda de assunto; vírgula, parêntese e ponto no meio
/// do nome não o encerram enquanto houver uma extensão logo adiante.
pub(crate) fn scrub(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let prev = if i == 0 { ' ' } else { chars[i - 1] };
        let starts_boundary = !prev.is_alphanumeric() && prev != '_';
        let windows_drive = starts_boundary
            && chars[i].is_ascii_alphabetic()
            && chars.get(i + 1) == Some(&':')
            && matches!(chars.get(i + 2), Some('\\' | '/'));
        let unc = chars[i] == '\\' && chars.get(i + 1) == Some(&'\\') && starts_boundary;
        let unix = starts_boundary
            && chars[i] == '/'
            && chars.get(i + 1).is_some_and(|c| c.is_alphanumeric())
            && chars[i + 1..]
                .iter()
                .take_while(|c| !c.is_whitespace())
                .any(|&c| c == '/');
        if windows_drive || unc || unix {
            let end = if matches!(prev, '"' | '\'' | '`') {
                quoted_end(&chars, i, prev)
            } else {
                None
            }
            .unwrap_or_else(|| unquoted_end(&chars, i));
            out.push_str("<caminho>");
            i = end.max(i + 1);
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[tauri::command]
pub(crate) fn telemetry_state(app: AppHandle) -> TelemetryState {
    TelemetryState {
        available: DSN.is_some_and(|d| !d.is_empty()),
        consent: read(&app),
    }
}

#[tauri::command]
pub(crate) fn telemetry_set(app: AppHandle, enabled: bool) {
    write(&app, if enabled { Consent::On } else { Consent::Off });
    apply(&app, enabled);
}

/// Erros do lado da interface (exceções não tratadas) entram no mesmo canal de `ERROR`.
#[tauri::command]
pub(crate) fn telemetry_report_frontend(
    kind: String,
    message: String,
    stack: Option<String>,
) -> IpcResult<()> {
    if kind.len() > 40 {
        return Err(IpcError::internal("tipo de erro longo demais"));
    }
    let message: String = message.chars().take(500).collect();
    let stack: String = stack.unwrap_or_default().chars().take(1500).collect();
    tracing::error!(target: "frontend", kind = %kind, stack = %scrub(&stack), "{}", scrub(&message));
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn scrub_hides_windows_paths() {
        assert_eq!(
            scrub(r"falha em C:\Users\ana\Music\Sets 2026\a b.mp3 ao ler"),
            "falha em <caminho> ao ler"
        );
        assert_eq!(
            scrub(r#"erro "C:\Users\ana\x y\z.wav" feio"#),
            r#"erro "<caminho>" feio"#
        );
    }

    #[test]
    fn scrub_hides_unix_paths_and_unc() {
        assert_eq!(
            scrub("abrindo /home/ana/musicas/a.flac agora"),
            "abrindo <caminho> agora"
        );
        assert_eq!(
            scrub(r"em \\nas\musicas\sets\a.mp3 sumiu"),
            "em <caminho> sumiu"
        );
    }

    #[test]
    fn scrub_keeps_plain_text() {
        let t = "falha ao iniciar o aplicativo: 3/4 etapas, taxa de 50% e/ou nada";
        assert_eq!(scrub(t), t);
        assert_eq!(scrub("use a razão 4/3 aqui"), "use a razão 4/3 aqui");
    }

    #[test]
    fn before_send_cleans_fields_user_and_device() {
        use sentry::protocol::{Context, Event, User, Value};
        let mut fields = std::collections::BTreeMap::new();
        fields.insert(
            "file".to_owned(),
            Value::from(r"C:\Users\ana\Music\faixa.mp3"),
        );
        let mut event = Event {
            message: Some(r"falha em C:\Users\ana\Music\faixa.mp3".into()),
            user: Some(User::default()),
            server_name: Some("PC-DA-ANA".into()),
            ..Event::default()
        };
        event
            .contexts
            .insert("Rust Tracing Fields".into(), Context::Other(fields));
        event.tags.insert("arquivo".into(), r"D:\Sets\a.wav".into());
        let out = before_send(event).expect("o evento passa");
        assert_eq!(out.message.as_deref(), Some("falha em <caminho>"));
        assert!(out.user.is_none() && out.server_name.is_none());
        let Some(Context::Other(map)) = out.contexts.get("Rust Tracing Fields") else {
            panic!("contexto sumiu");
        };
        assert_eq!(map.get("file"), Some(&Value::from("<caminho>")));
        assert_eq!(
            out.tags.get("arquivo").map(String::as_str),
            Some("<caminho>")
        );
    }

    // Os nomes abaixo são inventados; o formato imita o que o Tauri e o app registram.

    #[test]
    fn scrub_quoted_path_goes_to_the_closing_quote() {
        // Vírgula, parêntese e ponto no nome do arquivo não encerram o caminho.
        assert_eq!(
            scrub(
                r#"asset protocol path "C:\Users\ana\Musicas\Banda A, Banda B - Faixa (Mix).mp3" is not valid: x"#
            ),
            r#"asset protocol path "<caminho>" is not valid: x"#
        );
        // Apóstrofo no nome ("MC's") não encerra o caminho.
        assert_eq!(
            scrub(r#"erro "C:\Users\ana\Musicas\MC's Dupla - Faixa Nova.mp3" aqui"#),
            r#"erro "<caminho>" aqui"#
        );
        assert_eq!(
            scrub(r#"erro "/home/ana/musicas/Banda A, Banda B - Faixa (Mix).mp3" aqui"#),
            r#"erro "<caminho>" aqui"#
        );
    }

    #[test]
    fn scrub_single_quoted_path_ignores_apostrophes_in_the_name() {
        assert_eq!(
            scrub(r"falhou em 'C:\Users\ana\Musicas\MC's Dupla, Banda B.mp3' depois"),
            "falhou em '<caminho>' depois"
        );
        assert_eq!(
            scrub(r"falhou em 'C:\Users\ana\Musicas\Faixa.mp3'"),
            "falhou em '<caminho>'"
        );
    }

    #[test]
    fn scrub_unquoted_path_keeps_names_with_commas_and_parentheses() {
        assert_eq!(
            scrub(r"falha em C:\Users\ana\Musicas\Banda A, Banda B - Faixa (Mix).mp3 ao ler"),
            "falha em <caminho> ao ler"
        );
        // O valor inteiro de um campo é só o caminho.
        assert_eq!(
            scrub(r"C:\Users\ana\Musicas\Banda A, Banda B - Faixa (Mix).mp3"),
            "<caminho>"
        );
        assert_eq!(
            scrub(r"ler C:\Users\ana\Musicas\MC's Dupla - Faixa.wav agora"),
            "ler <caminho> agora"
        );
        // Dois pontos depois do caminho encerram: é a mensagem de erro que vem em seguida.
        assert_eq!(
            scrub(r"C:\Users\ana\Musicas\Faixa.mp3: arquivo não encontrado"),
            "<caminho>: arquivo não encontrado"
        );
    }

    #[test]
    fn same_error_for_different_tracks_collapses_to_one_message() {
        let a = scrub(r#"path "C:\Users\ana\Musicas\Banda A, Faixa Um (Mix).mp3" is not valid"#);
        let b = scrub(r#"path "C:\Users\ana\Musicas\MC's Dupla - Faixa Dois.mp3" is not valid"#);
        assert_eq!(a, b);
    }

    #[test]
    fn clean_event_hides_user_name_in_threads_and_images() {
        use sentry::protocol::{
            DebugImage, Event, Frame, Stacktrace, SymbolicDebugImage, Thread, Values,
        };
        let exe = r"C:\Users\ana\AppData\Local\DJPro\djpro-app.exe";
        let frame = |package: &str| Frame {
            package: Some(package.into()),
            filename: Some(r"C:\Users\ana\.cargo\registry\src\x\lib.rs".into()),
            abs_path: Some(r"C:\Users\ana\.cargo\registry\src\x\lib.rs".into()),
            function: Some("djpro::scan::run".into()),
            ..Frame::default()
        };
        let stack = || Stacktrace {
            frames: vec![frame(exe), frame(r"C:\Windows\SYSTEM32\ntdll.dll")],
            ..Stacktrace::default()
        };
        let mut event = Event {
            threads: Values::from(vec![Thread {
                name: Some("tokio-rt-worker".into()),
                stacktrace: Some(stack()),
                raw_stacktrace: Some(stack()),
                ..Thread::default()
            }]),
            stacktrace: Some(stack()),
            culprit: Some(r"em C:\Users\ana\Musicas\a.mp3".into()),
            ..Event::default()
        };
        event
            .debug_meta
            .to_mut()
            .images
            .push(DebugImage::Symbolic(SymbolicDebugImage {
                name: exe.into(),
                arch: None,
                image_addr: 0.into(),
                image_size: 0,
                image_vmaddr: 0.into(),
                id: sentry::types::DebugId::default(),
                code_id: None,
                debug_file: Some(r"C:\Users\ana\build\djpro_app.pdb".into()),
            }));
        event.modules.insert("djpro".into(), exe.into());

        clean_event(&mut event);

        let json = serde_json::to_string(&event).expect("serializa");
        for resto in ["Users", "AppData", ".cargo", "Musicas"] {
            assert!(!json.contains(resto), "sobrou {resto}: {json}");
        }
        let frames = &event.threads.values[0]
            .stacktrace
            .as_ref()
            .expect("pilha da thread")
            .frames;
        assert_eq!(frames[0].package.as_deref(), Some("djpro-app.exe"));
        assert_eq!(frames[1].package.as_deref(), Some("ntdll.dll"));
        assert_eq!(frames[0].filename.as_deref(), Some("lib.rs"));
        assert_eq!(frames[0].function.as_deref(), Some("djpro::scan::run"));
        assert_eq!(event.culprit.as_deref(), Some("em <caminho>"));
        let Some(DebugImage::Symbolic(img)) = event.debug_meta.images.first() else {
            panic!("imagem sumiu");
        };
        assert_eq!(img.name, "djpro-app.exe");
    }

    #[test]
    fn consent_defaults_to_unset() {
        let stored: Stored = serde_json::from_str("{}").unwrap_or_default();
        assert_eq!(stored.consent, Consent::Unset);
        let on: Stored = serde_json::from_str(r#"{"consent":"on"}"#).expect("json");
        assert_eq!(on.consent, Consent::On);
    }
}
