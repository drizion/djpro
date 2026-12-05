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

    event.user = None;
    event.server_name = None;
    if let Some(m) = event.message.as_mut() {
        *m = scrub(m);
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
        if let Some(st) = ex.stacktrace.as_mut() {
            for f in &mut st.frames {
                // Sem o caminho da máquina de quem compilou nem dos arquivos do usuário.
                f.abs_path = None;
                f.pre_context.clear();
                f.post_context.clear();
                f.context_line = None;
                f.vars.clear();
            }
        }
    }
    // Nome do dispositivo e do usuário do SO não saem.
    event.contexts.remove("device");
    // Os campos do `tracing` (ex.: `file = ...`) viram contexto, extras e etiquetas: tudo passa
    // pelo filtro de caminhos.
    for ctx in event.contexts.values_mut() {
        if let sentry::protocol::Context::Other(map) = ctx {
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
    Some(event)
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

/// Troca caminhos de arquivo por `<caminho>`.
///
/// Reconhece `C:\…`, `C:/…`, `\\servidor\…` e `/pasta/…` (com ao menos dois níveis). O caminho
/// termina em aspas, quebra de linha ou, se já acabou numa extensão conhecida, no espaço.
pub(crate) fn scrub(text: &str) -> String {
    const EXTENSIONS: [&str; 10] = [
        ".mp3", ".wav", ".flac", ".aiff", ".aif", ".m4a", ".ogg", ".djpro", ".db", ".sqlite",
    ];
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
            let mut j = i;
            while j < chars.len() {
                let c = chars[j];
                if matches!(c, '"' | '\'' | '\n' | '\r' | '<' | '>' | '|' | '`') {
                    break;
                }
                if c.is_whitespace() {
                    let so_far: String = chars[i..j].iter().collect::<String>().to_lowercase();
                    if EXTENSIONS.iter().any(|e| so_far.ends_with(e))
                        || so_far.ends_with([':', ',', ';', ')'])
                    {
                        break;
                    }
                }
                j += 1;
            }
            out.push_str("<caminho>");
            i = j;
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

    #[test]
    fn consent_defaults_to_unset() {
        let stored: Stored = serde_json::from_str("{}").unwrap_or_default();
        assert_eq!(stored.consent, Consent::Unset);
        let on: Stored = serde_json::from_str(r#"{"consent":"on"}"#).expect("json");
        assert_eq!(on.consent, Consent::On);
    }
}
