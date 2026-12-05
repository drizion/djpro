//! Contagem anônima de pessoas ativas (opcional: o DJ pode recusar na pergunta do passeio ou em Ajustes).
//!
//! O objetivo é só saber **quantas** instalações estão em uso por dia, para o mantenedor medir o
//! alcance do projeto. Regras (docs/PRIVACIDADE.md, seção 3):
//! - **só com o consentimento** do DJ (pergunta no passeio de boas-vindas, ajustável em Ajustes) e
//!   só se o build tiver um destino (`DJPRO_STATS_URL` na compilação; sem ele o recurso nem existe);
//! - no máximo **um envio por dia** (data UTC), com quatro campos: um identificador aleatório da
//!   instalação, a versão do app, o sistema operacional e a arquitetura. Nada de biblioteca,
//!   músicas, caminhos, telas visitadas, nome de usuário ou da máquina;
//! - o identificador é um UUID v4 sorteado ao ligar a opção. Não deriva de hardware, de usuário
//!   nem de arquivo, e **é apagado ao desligar** (ligar de novo sorteia outro);
//! - o servidor não deve guardar o endereço IP (exemplo em `docs/exemplos/contador-worker.js`);
//! - falha de rede nunca incomoda: tenta de novo mais tarde, em silêncio;
//! - builds de desenvolvimento nunca enviam, para não sujar a contagem.
//!
//! A escolha e o identificador ficam em `uso.json`, na pasta de configuração do app.

#![allow(clippy::needless_pass_by_value)]

use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::telemetry::Consent;

/// Endereço que recebe a contagem, definido na compilação (segredo de CI; vazio em builds locais).
const URL: Option<&str> = option_env!("DJPRO_STATS_URL");

/// De quanto em quanto tempo o app confere se já é um dia novo. O envio em si é diário.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Espera depois de abrir o app, para não competir com a abertura da biblioteca.
const FIRST_DELAY: Duration = Duration::from_secs(20);
const TIMEOUT: Duration = Duration::from_secs(10);

/// Um envio por vez (abertura e ligar a opção podem coincidir).
static SENDING: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
struct Stored {
    consent: Consent,
    /// Identificador aleatório da instalação; só existe com a opção ligada.
    id: Option<String>,
    /// Último dia (UTC, `AAAA-MM-DD`) em que o envio deu certo.
    last_day: Option<String>,
}

/// Estado mostrado em Ajustes e no passeio.
#[derive(Debug, Serialize)]
pub(crate) struct UsageState {
    /// O build tem um destino para a contagem? Sem isso a opção nem aparece.
    available: bool,
    consent: Consent,
}

/// O que sai da máquina, e nada além disso.
#[derive(Debug, Serialize)]
struct Ping<'a> {
    id: &'a str,
    version: &'a str,
    os: &'a str,
    arch: &'a str,
}

fn endpoint() -> Option<&'static str> {
    URL.filter(|u| !u.is_empty())
}

fn file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("uso.json"))
}

fn read(app: &AppHandle) -> Stored {
    file(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write(app: &AppHandle, stored: &Stored) {
    let Some(path) = file(app) else { return };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match serde_json::to_string(stored) {
        Ok(json) => {
            if let Err(e) = fs::write(&path, json) {
                tracing::debug!(error = %e, "não foi possível guardar a escolha de uso");
            }
        }
        Err(e) => tracing::debug!(error = %e, "falha ao serializar a escolha de uso"),
    }
}

/// Dia de hoje em UTC, `AAAA-MM-DD`.
fn today() -> String {
    // `Timestamp` sempre se escreve em UTC (`2026-12-05T17:20:00Z`): os 10 primeiros são o dia.
    jiff::Timestamp::now()
        .to_string()
        .chars()
        .take(10)
        .collect()
}

/// Já está na hora de enviar? Só com a opção ligada e uma vez por dia.
fn is_due(stored: &Stored, today: &str) -> bool {
    stored.consent == Consent::On && stored.last_day.as_deref() != Some(today)
}

/// Estado depois de o DJ desligar: o identificador deixa de existir.
fn turned_off() -> Stored {
    Stored {
        consent: Consent::Off,
        id: None,
        last_day: None,
    }
}

/// Estado depois de o DJ ligar: sorteia um identificador novo se ainda não houver.
fn turned_on(mut stored: Stored) -> Stored {
    stored.consent = Consent::On;
    if stored.id.is_none() {
        stored.id = Some(uuid::Uuid::new_v4().to_string());
    }
    stored
}

fn body(id: &str) -> serde_json::Result<String> {
    serde_json::to_string(&Ping {
        id,
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    })
}

/// Envia a contagem de hoje, se for o caso. Silencioso: qualquer falha fica para a próxima.
fn ping_once(app: &AppHandle) {
    // Builds de desenvolvimento não contam.
    if cfg!(debug_assertions) {
        return;
    }
    let Some(url) = endpoint() else { return };
    let _lock = SENDING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut stored = read(app);
    let day = today();
    if !is_due(&stored, &day) {
        return;
    }
    if stored.id.is_none() {
        stored = turned_on(stored);
        write(app, &stored);
    }
    let Some(id) = stored.id.clone() else { return };
    let Ok(json) = body(&id) else { return };
    let sent = reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .and_then(|c| {
            c.post(url)
                .header("content-type", "application/json")
                .body(json)
                .send()
        })
        .and_then(reqwest::blocking::Response::error_for_status);
    match sent {
        Ok(_) => {
            stored.last_day = Some(day);
            write(app, &stored);
        }
        Err(e) => tracing::debug!(error = %e, "contagem de uso não enviada"),
    }
}

/// Inicia a rotina em segundo plano. Chamado ao abrir o app.
pub(crate) fn init(app: &AppHandle) {
    if endpoint().is_none() {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(FIRST_DELAY);
        loop {
            ping_once(&app);
            thread::sleep(CHECK_EVERY);
        }
    });
}

#[tauri::command]
pub(crate) fn usage_state(app: AppHandle) -> UsageState {
    UsageState {
        available: endpoint().is_some(),
        consent: read(&app).consent,
    }
}

#[tauri::command]
pub(crate) fn usage_set(app: AppHandle, enabled: bool) {
    if enabled {
        write(&app, &turned_on(read(&app)));
        let app = app.clone();
        thread::spawn(move || ping_once(&app));
    } else {
        write(&app, &turned_off());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn on(last_day: Option<&str>) -> Stored {
        Stored {
            consent: Consent::On,
            id: Some("x".into()),
            last_day: last_day.map(str::to_owned),
        }
    }

    #[test]
    fn so_envia_com_consentimento() {
        assert!(!is_due(&Stored::default(), "2026-12-05"));
        assert!(!is_due(&turned_off(), "2026-12-05"));
        assert!(is_due(&on(None), "2026-12-05"));
    }

    #[test]
    fn envia_no_maximo_uma_vez_por_dia() {
        assert!(!is_due(&on(Some("2026-12-05")), "2026-12-05"));
        assert!(is_due(&on(Some("2026-12-04")), "2026-12-05"));
    }

    #[test]
    fn desligar_apaga_o_identificador() {
        let off = turned_off();
        assert_eq!(off.id, None);
        assert_eq!(off.last_day, None);
        assert_eq!(off.consent, Consent::Off);
    }

    #[test]
    fn ligar_de_novo_sorteia_outro_identificador() {
        let first = turned_on(Stored::default());
        let again = turned_on(turned_off());
        let (a, b) = (first.id.clone().unwrap(), again.id.unwrap());
        assert_ne!(a, b);
        // v4: aleatório puro, sem relógio nem máquina.
        assert_eq!(uuid::Uuid::parse_str(&a).unwrap().get_version_num(), 4);
        // Ligar com um identificador já existente não troca o dele.
        assert_eq!(turned_on(first).id.unwrap(), a);
    }

    #[test]
    fn o_envio_leva_so_quatro_campos() {
        let json: serde_json::Value = serde_json::from_str(&body("abc").unwrap()).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["arch", "id", "os", "version"]);
    }

    #[test]
    fn o_dia_vem_no_formato_esperado() {
        let d = today();
        assert_eq!(d.len(), 10);
        assert_eq!(d.matches('-').count(), 2);
    }
}
