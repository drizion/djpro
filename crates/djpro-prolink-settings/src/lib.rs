//! Pro DJ Link, fase 4: **Load Settings**, o comando que aplica opções de My Settings a um
//! player pela rede, sem mexer no pendrive (issue #95, `docs/PRO_DJ_LINK.md`).
//!
//! Este é o **único** crate do DJPro que envia pacote a um aparelho. Por isso:
//!
//! - **desligado por padrão**: [`SendPolicy::default`] não envia nada;
//! - envio só com confirmação explícita **do mesmo player** que vai receber;
//! - o pacote pode ser montado e mostrado (`build`) sem rede nenhuma: é o modo de prévia;
//! - só **opções de player**; o mixer não responde ao comando (relato do autor do protocolo);
//! - **não validado em aparelho**. O layout vem da documentação pública; os bytes que ela não
//!   explica ficam em zero. Antes de ligar de verdade, confira com uma captura (Wireshark) do
//!   Rekordbox ou do beat-link enviando o mesmo comando.
//!
//! Limitação conhecida: os players só costumam aceitar comandos de um aparelho que se anunciou
//! na rede (como um CDJ virtual). O DJPro ainda **não se anuncia** (a escuta da fase 1 nunca
//! envia); sem isso o player pode simplesmente ignorar o pacote.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Porta dos comandos aos players.
pub const PORT: u16 = 50002;
const HEADER: [u8; 10] = *b"Qspt1WmJOL";
const KIND_LOAD_SETTINGS: u8 = 0x34;
const PACKET_LEN: usize = 0x74;
/// Bytes depois do campo de tamanho (`0x74 - 0x24`).
const LEN_AFTER_LENGTH: u16 = 0x50;
const SENDER_NAME: &[u8] = b"DJPro";

/// Uma opção de player: nome estável, posição no pacote e valores aceitos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub offset: usize,
    /// Byte que representa a primeira escolha (`0x80` ou `0x81`).
    pub base: u8,
    /// Maior índice de escolha (0 = primeira).
    pub max: u8,
}

const fn f(name: &'static str, offset: usize, base: u8, max: u8) -> Field {
    Field {
        name,
        offset,
        base,
        max,
    }
}

/// Opções de player do Load Settings (documentação pública do protocolo). Cada valor de um
/// [`PlayerSettings`] é o **índice** da escolha, de 0 até `max`; o byte enviado é `base + índice`.
pub const FIELDS: [Field; 26] = [
    f("on_air_display", 0x2c, 0x80, 1),
    f("lcd_brightness", 0x2d, 0x81, 4),
    f("quantize", 0x2e, 0x80, 1),
    f("auto_cue_level", 0x2f, 0x80, 8),
    f("language", 0x30, 0x81, 17),
    f("jog_ring_brightness", 0x32, 0x80, 2),
    f("jog_ring_indicator", 0x33, 0x80, 1),
    f("slip_flashing", 0x34, 0x80, 1),
    f("disc_slot_brightness", 0x38, 0x80, 2),
    f("eject_load_lock", 0x39, 0x80, 1),
    f("sync", 0x3a, 0x80, 1),
    f("autoplay", 0x3b, 0x80, 1),
    f("quantize_beat", 0x3c, 0x80, 3),
    f("hot_cue_auto_load", 0x3d, 0x80, 2),
    f("hot_cue_color", 0x3e, 0x80, 1),
    f("needle_lock", 0x41, 0x80, 1),
    f("time_mode", 0x44, 0x80, 1),
    f("jog_mode", 0x45, 0x80, 1),
    f("auto_cue", 0x46, 0x80, 1),
    f("master_tempo", 0x47, 0x80, 1),
    f("tempo_range", 0x48, 0x80, 3),
    f("phase_meter", 0x49, 0x80, 1),
    f("vinyl_speed_adjust", 0x4c, 0x80, 2),
    f("jog_display", 0x4d, 0x80, 3),
    f("pad_brightness", 0x4e, 0x81, 3),
    f("jog_lcd_brightness", 0x4f, 0x81, 4),
];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("falta a opção \"{0}\": o comando troca todas as opções de uma vez")]
    Missing(&'static str),
    #[error("opção desconhecida: \"{0}\"")]
    UnknownField(String),
    #[error("valor {value} fora do limite (0 a {max}) para \"{name}\"")]
    OutOfRange {
        name: &'static str,
        value: u8,
        max: u8,
    },
    #[error("número de player inválido: {0} (use 1 a 6)")]
    BadDevice(u8),
    #[error("o DJPro não pode se passar pelo player {0}: já existe um aparelho com esse número")]
    DeviceInUse(u8),
}

impl SettingsError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Missing(_) => "prolink_settings_missing",
            Self::UnknownField(_) => "prolink_settings_unknown",
            Self::OutOfRange { .. } => "prolink_settings_range",
            Self::BadDevice(_) => "prolink_device_invalid",
            Self::DeviceInUse(_) => "prolink_device_in_use",
        }
    }
}

/// Um perfil de opções de player. Guardado como JSON: `{"quantize": 1, "language": 0, ...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlayerSettings {
    values: std::collections::BTreeMap<String, u8>,
}

impl PlayerSettings {
    /// Cria o perfil a partir de pares (nome, índice da escolha).
    ///
    /// # Errors
    ///
    /// Opção desconhecida, valor fora do limite ou opção faltando (o comando é tudo ou nada: o
    /// DJPro não adivinha o que não foi dito).
    pub fn new(values: &[(&str, u8)]) -> Result<Self, SettingsError> {
        let mut map = std::collections::BTreeMap::new();
        for (name, v) in values {
            map.insert((*name).to_owned(), *v);
        }
        Self::from_map(map)
    }

    /// Lê o perfil de um JSON.
    ///
    /// # Errors
    ///
    /// JSON inválido (como `UnknownField`) ou as mesmas recusas de [`PlayerSettings::new`].
    pub fn from_json(text: &str) -> Result<Self, SettingsError> {
        let map: std::collections::BTreeMap<String, u8> =
            serde_json::from_str(text).map_err(|e| SettingsError::UnknownField(e.to_string()))?;
        Self::from_map(map)
    }

    fn from_map(map: std::collections::BTreeMap<String, u8>) -> Result<Self, SettingsError> {
        if let Some(name) = map
            .keys()
            .find(|k| !FIELDS.iter().any(|f| f.name == k.as_str()))
        {
            return Err(SettingsError::UnknownField(name.clone()));
        }
        for field in &FIELDS {
            let v = *map
                .get(field.name)
                .ok_or(SettingsError::Missing(field.name))?;
            if v > field.max {
                return Err(SettingsError::OutOfRange {
                    name: field.name,
                    value: v,
                    max: field.max,
                });
            }
        }
        Ok(Self { values: map })
    }

    fn byte(&self, field: &Field) -> u8 {
        // `from_map` garante que todas as opções existem e estão no limite.
        field.base + self.values.get(field.name).copied().unwrap_or(0)
    }
}

/// Monta o pacote Load Settings (116 bytes). Não usa rede.
///
/// `as_device` é o número que o DJPro usa como remetente e `target_player` o player que recebe.
/// Os bytes que a documentação não explica ficam em zero.
///
/// # Errors
///
/// Números fora de 1 a 6, ou `as_device` igual a algum número em `occupied` (players vistos na
/// rede) ou ao próprio alvo.
pub fn build(
    settings: &PlayerSettings,
    as_device: u8,
    target_player: u8,
    occupied: &[u8],
) -> Result<[u8; PACKET_LEN], SettingsError> {
    for d in [as_device, target_player] {
        if !(1..=6).contains(&d) {
            return Err(SettingsError::BadDevice(d));
        }
    }
    if as_device == target_player || occupied.contains(&as_device) {
        return Err(SettingsError::DeviceInUse(as_device));
    }
    let mut p = [0u8; PACKET_LEN];
    p[..10].copy_from_slice(&HEADER);
    p[0x0a] = KIND_LOAD_SETTINGS;
    p[0x0b..0x0b + SENDER_NAME.len()].copy_from_slice(SENDER_NAME);
    p[0x1f] = 0x02;
    p[0x20] = as_device;
    p[0x21] = target_player;
    p[0x22..0x24].copy_from_slice(&LEN_AFTER_LENGTH.to_be_bytes());
    for field in &FIELDS {
        p[field.offset] = settings.byte(field);
    }
    Ok(p)
}

/// Política de envio. O padrão **não envia**.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SendPolicy {
    /// Interruptor geral (desligado por padrão).
    pub enabled: bool,
    /// Player que o usuário confirmou, de forma explícita, como destino deste envio.
    pub confirmed_player: Option<u8>,
}

#[derive(Debug, Error)]
pub enum SendError {
    #[error("o envio de comandos a aparelhos está desligado")]
    Disabled,
    #[error("o envio não foi confirmado para o player {0}")]
    NotConfirmed(u8),
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error("falha ao enviar: {0}")]
    Io(#[from] std::io::Error),
}

impl SendError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Disabled => "prolink_send_disabled",
            Self::NotConfirmed(_) => "prolink_send_unconfirmed",
            Self::Settings(e) => e.code(),
            Self::Io(_) => "prolink_send_io",
        }
    }
}

/// Confere a política (sem rede). Separado para ser testável e reutilizado pela interface.
///
/// # Errors
///
/// [`SendError::Disabled`] ou [`SendError::NotConfirmed`].
pub fn authorize(policy: SendPolicy, target_player: u8) -> Result<(), SendError> {
    if !policy.enabled {
        return Err(SendError::Disabled);
    }
    if policy.confirmed_player != Some(target_player) {
        return Err(SendError::NotConfirmed(target_player));
    }
    Ok(())
}

/// Envia o comando ao player. **Só roda se a política deixar**; confere antes de abrir o soquete.
///
/// # Errors
///
/// Política não satisfeita, perfil/números inválidos ou falha de rede.
pub fn send(
    policy: SendPolicy,
    settings: &PlayerSettings,
    as_device: u8,
    target_player: u8,
    target_ip: Ipv4Addr,
    occupied: &[u8],
) -> Result<(), SendError> {
    authorize(policy, target_player)?;
    let packet = build(settings, as_device, target_player, occupied)?;
    let socket = UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)))?;
    socket.send_to(&packet, SocketAddr::V4(SocketAddrV4::new(target_ip, PORT)))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_zero() -> Vec<(&'static str, u8)> {
        FIELDS.iter().map(|f| (f.name, 0)).collect()
    }

    #[test]
    fn pacote_tem_o_formato_documentado() {
        let mut v = all_zero();
        v.iter_mut().find(|(n, _)| *n == "quantize").unwrap().1 = 1;
        v.iter_mut().find(|(n, _)| *n == "language").unwrap().1 = 17;
        let s = PlayerSettings::new(&v).unwrap();
        let p = build(&s, 5, 1, &[1, 2]).unwrap();
        assert_eq!(p.len(), 116);
        assert_eq!(&p[..10], b"Qspt1WmJOL");
        assert_eq!((p[0x0a], p[0x1f], p[0x20], p[0x21]), (0x34, 2, 5, 1));
        assert_eq!(&p[0x22..0x24], &[0x00, 0x50]);
        assert_eq!(p[0x2c], 0x80); // on-air desligado
        assert_eq!(p[0x2d], 0x81); // brilho do LCD, primeira escolha
        assert_eq!(p[0x2e], 0x81); // quantize ligado
        assert_eq!(p[0x30], 0x92); // último idioma
        // bytes sem documentação seguem em zero
        for i in [
            0x24, 0x31, 0x35, 0x36, 0x37, 0x3f, 0x40, 0x42, 0x43, 0x4a, 0x4b, 0x50, 0x73,
        ] {
            assert_eq!(p[i], 0, "byte {i:#x}");
        }
    }

    #[test]
    fn perfil_incompleto_ou_fora_do_limite_e_recusado() {
        let mut v = all_zero();
        v.pop();
        assert!(matches!(
            PlayerSettings::new(&v),
            Err(SettingsError::Missing(_))
        ));
        let mut v = all_zero();
        v[0].1 = 2;
        assert!(matches!(
            PlayerSettings::new(&v),
            Err(SettingsError::OutOfRange { .. })
        ));
        assert!(matches!(
            PlayerSettings::new(&[("nao_existe", 0)]),
            Err(SettingsError::UnknownField(_))
        ));
    }

    #[test]
    fn nao_se_passa_por_um_aparelho_que_existe() {
        let s = PlayerSettings::new(&all_zero()).unwrap();
        assert_eq!(
            build(&s, 2, 1, &[1, 2]).unwrap_err(),
            SettingsError::DeviceInUse(2)
        );
        assert_eq!(
            build(&s, 1, 1, &[]).unwrap_err(),
            SettingsError::DeviceInUse(1)
        );
        assert_eq!(
            build(&s, 9, 1, &[]).unwrap_err(),
            SettingsError::BadDevice(9)
        );
    }

    #[test]
    fn json_vai_e_volta() {
        let s = PlayerSettings::new(&all_zero()).unwrap();
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(PlayerSettings::from_json(&text).unwrap(), s);
    }

    #[test]
    fn padrao_nao_envia() {
        assert!(matches!(
            authorize(SendPolicy::default(), 1),
            Err(SendError::Disabled)
        ));
        let ligado = SendPolicy {
            enabled: true,
            confirmed_player: None,
        };
        assert!(matches!(
            authorize(ligado, 1),
            Err(SendError::NotConfirmed(1))
        ));
        let outro = SendPolicy {
            enabled: true,
            confirmed_player: Some(2),
        };
        assert!(matches!(
            authorize(outro, 1),
            Err(SendError::NotConfirmed(1))
        ));
        let ok = SendPolicy {
            enabled: true,
            confirmed_player: Some(1),
        };
        assert!(authorize(ok, 1).is_ok());
    }

    #[test]
    fn envio_negado_nao_abre_rede() {
        // Com a política padrão o `send` volta antes de qualquer soquete: o erro é `Disabled`.
        let s = PlayerSettings::new(&all_zero()).unwrap();
        let r = send(SendPolicy::default(), &s, 5, 1, Ipv4Addr::LOCALHOST, &[]);
        assert!(matches!(r, Err(SendError::Disabled)));
    }
}
