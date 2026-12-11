//! Leitura (sem envio) dos pacotes UDP do Pro DJ Link.
//!
//! Portas: 50000 (anúncios dos aparelhos), 50001 (batidas e posição), 50002 (estado dos
//! players e do mixer). Todos os pacotes começam com o mesmo cabeçalho de 10 bytes.
//! **Não validado em aparelho**: os deslocamentos abaixo vêm da documentação pública.

use std::net::Ipv4Addr;

use serde::Serialize;

/// Porta dos anúncios (aparelho entra/sai da rede).
pub const PORT_ANNOUNCE: u16 = 50000;
/// Porta das batidas e da posição precisa.
pub const PORT_BEAT: u16 = 50001;
/// Porta do estado dos players e do mixer.
pub const PORT_STATUS: u16 = 50002;

/// Cabeçalho comum a todos os pacotes (`Qspt1WmJOL`).
pub const MAGIC: [u8; 10] = *b"Qspt1WmJOL";

const OFF_KIND: usize = 0x0a;
const OFF_NAME: usize = 0x0b;
const NAME_LEN: usize = 20;

// Anúncio (porta 50000, tipo 0x06).
const KIND_KEEPALIVE: u8 = 0x06;
const LEN_KEEPALIVE_MIN: usize = 0x36;
const OFF_ANN_PLAYER: usize = 0x24;
const OFF_ANN_MAC: usize = 0x26;
const OFF_ANN_IP: usize = 0x2c;

// Batida (porta 50001, tipo 0x28) e posição precisa (tipo 0x0b, CDJ-3000).
const KIND_BEAT: u8 = 0x28;
const LEN_BEAT_MIN: usize = 0x60;
const OFF_BEAT_PLAYER: usize = 0x21;
const OFF_BEAT_BPM: usize = 0x5a;
const OFF_BEAT_IN_BAR: usize = 0x5c;
const KIND_POSITION: u8 = 0x0b;
const LEN_POSITION_MIN: usize = 0x3c;
const OFF_POS_LENGTH_S: usize = 0x24;
const OFF_POS_MS: usize = 0x28;

// Estado do player (porta 50002, tipo 0x0a).
const KIND_CDJ_STATUS: u8 = 0x0a;
const LEN_STATUS_MIN: usize = 0xd0;
const OFF_ST_PLAYER: usize = 0x21;
const OFF_ST_SRC_PLAYER: usize = 0x28;
const OFF_ST_SLOT: usize = 0x29;
const OFF_ST_TRACK_TYPE: usize = 0x2a;
const OFF_ST_REKORDBOX_ID: usize = 0x2c;
const OFF_ST_TRACK_NUMBER: usize = 0x32;
const OFF_ST_PLAY_STATE: usize = 0x7b;
const OFF_ST_FLAGS: usize = 0x89;
const OFF_ST_PITCH: usize = 0x8c;
const OFF_ST_BPM: usize = 0x92;
const OFF_ST_BEAT_NUMBER: usize = 0xa0;
const OFF_ST_BEAT_IN_BAR: usize = 0xa6;

const FLAG_PLAYING: u8 = 0x40;
const FLAG_MASTER: u8 = 0x20;
const FLAG_SYNC: u8 = 0x10;
const FLAG_ON_AIR: u8 = 0x08;
/// BPM "sem valor" nos pacotes.
const BPM_NONE: u16 = 0xffff;
/// Pitch 0 % (velocidade normal) nos pacotes de estado.
const PITCH_NORMAL: f64 = 1_048_576.0;

/// Um aparelho que apareceu na rede.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Announce {
    pub name: String,
    pub player: u8,
    pub ip: Ipv4Addr,
    pub mac: [u8; 6],
}

/// Estado de reprodução do player (byte de estado 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayState {
    NoTrack,
    Loading,
    Playing,
    Looping,
    Paused,
    Cued,
    CuePlaying,
    Searching,
    Ended,
    Unknown(u8),
}

impl PlayState {
    fn from_byte(b: u8) -> Self {
        match b {
            0 => Self::NoTrack,
            2 => Self::Loading,
            3 => Self::Playing,
            4 => Self::Looping,
            5 => Self::Paused,
            6 => Self::Cued,
            7 | 8 => Self::CuePlaying,
            9 => Self::Searching,
            0x11 => Self::Ended,
            other => Self::Unknown(other),
        }
    }

    /// O som está saindo do deck (tocando, em loop ou prévia de cue)?
    #[must_use]
    pub fn is_audible(self) -> bool {
        matches!(self, Self::Playing | Self::Looping)
    }
}

/// Estado de um player (porta 50002).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[allow(clippy::struct_excessive_bools)] // espelha os bits do byte de flags do pacote
pub struct Status {
    pub name: String,
    pub player: u8,
    /// Player de onde a faixa foi carregada (o próprio ou outro, pela rede).
    pub source_player: u8,
    /// 1 CD, 2 SD, 3 USB, 4 rekordbox (computador).
    pub slot: u8,
    /// 1 rekordbox, 2 sem análise, 5 CD de áudio.
    pub track_type: u8,
    /// Id da faixa na biblioteca do aparelho de origem (no Pendrive DJPro, o id do `export.pdb`).
    pub rekordbox_id: u32,
    pub track_number: u16,
    pub state: PlayState,
    pub playing: bool,
    pub master: bool,
    pub sync: bool,
    pub on_air: bool,
    /// BPM da faixa já com o pitch aplicado; `None` sem faixa.
    pub bpm: Option<f64>,
    /// Ajuste de velocidade em % (0 = normal).
    pub pitch_percent: f64,
    pub beat_number: u32,
    pub beat_in_bar: u8,
}

/// Batida ou posição precisa (porta 50001).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Timing {
    Beat {
        player: u8,
        bpm: Option<f64>,
        beat_in_bar: u8,
    },
    Position {
        player: u8,
        length_s: u32,
        position_ms: u32,
    },
}

/// Pacote já interpretado.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Packet {
    Announce(Announce),
    Status(Status),
    Timing(Timing),
}

fn u16_be(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_be(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn name(b: &[u8]) -> Option<String> {
    let raw = b.get(OFF_NAME..OFF_NAME + NAME_LEN)?;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    Some(String::from_utf8_lossy(&raw[..end]).trim().to_owned())
}

fn bpm_from(raw: u16) -> Option<f64> {
    (raw != BPM_NONE && raw != 0).then(|| f64::from(raw) / 100.0)
}

/// Interpreta um pacote recebido em `port`. Devolve `None` para o que não é Pro DJ Link, é curto
/// demais ou é um tipo que a fase 1 não usa. Nunca entra em pânico.
#[must_use]
pub fn parse(port: u16, bytes: &[u8]) -> Option<Packet> {
    if bytes.len() <= OFF_NAME + NAME_LEN || bytes[..MAGIC.len()] != MAGIC {
        return None;
    }
    let kind = bytes[OFF_KIND];
    match (port, kind) {
        (PORT_ANNOUNCE, KIND_KEEPALIVE) if bytes.len() >= LEN_KEEPALIVE_MIN => {
            let ip: [u8; 4] = bytes.get(OFF_ANN_IP..OFF_ANN_IP + 4)?.try_into().ok()?;
            let mac: [u8; 6] = bytes.get(OFF_ANN_MAC..OFF_ANN_MAC + 6)?.try_into().ok()?;
            Some(Packet::Announce(Announce {
                name: name(bytes)?,
                player: bytes[OFF_ANN_PLAYER],
                ip: Ipv4Addr::from(ip),
                mac,
            }))
        }
        (PORT_BEAT, KIND_BEAT) if bytes.len() >= LEN_BEAT_MIN => {
            Some(Packet::Timing(Timing::Beat {
                player: bytes[OFF_BEAT_PLAYER],
                bpm: bpm_from(u16_be(bytes, OFF_BEAT_BPM)?),
                beat_in_bar: bytes[OFF_BEAT_IN_BAR],
            }))
        }
        (PORT_BEAT, KIND_POSITION) if bytes.len() >= LEN_POSITION_MIN => {
            Some(Packet::Timing(Timing::Position {
                player: bytes[OFF_BEAT_PLAYER],
                length_s: u32_be(bytes, OFF_POS_LENGTH_S)?,
                position_ms: u32_be(bytes, OFF_POS_MS)?,
            }))
        }
        (PORT_STATUS, KIND_CDJ_STATUS) if bytes.len() >= LEN_STATUS_MIN => {
            let flags = bytes[OFF_ST_FLAGS];
            let pitch_raw = u32_be(bytes, OFF_ST_PITCH)?;
            let pitch = (f64::from(pitch_raw) - PITCH_NORMAL) / PITCH_NORMAL * 100.0;
            Some(Packet::Status(Status {
                name: name(bytes)?,
                player: bytes[OFF_ST_PLAYER],
                source_player: bytes[OFF_ST_SRC_PLAYER],
                slot: bytes[OFF_ST_SLOT],
                track_type: bytes[OFF_ST_TRACK_TYPE],
                rekordbox_id: u32_be(bytes, OFF_ST_REKORDBOX_ID)?,
                track_number: u16_be(bytes, OFF_ST_TRACK_NUMBER)?,
                state: PlayState::from_byte(bytes[OFF_ST_PLAY_STATE]),
                playing: flags & FLAG_PLAYING != 0,
                master: flags & FLAG_MASTER != 0,
                sync: flags & FLAG_SYNC != 0,
                on_air: flags & FLAG_ON_AIR != 0,
                bpm: bpm_from(u16_be(bytes, OFF_ST_BPM)?),
                pitch_percent: pitch,
                beat_number: u32_be(bytes, OFF_ST_BEAT_NUMBER)?,
                beat_in_bar: bytes[OFF_ST_BEAT_IN_BAR],
            }))
        }
        _ => None,
    }
}

/// Monta pacotes sintéticos para os testes (e para o `recorder`).
#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    fn base(kind: u8, len: usize, name: &str) -> Vec<u8> {
        let mut b = vec![0u8; len];
        b[..10].copy_from_slice(&MAGIC);
        b[OFF_KIND] = kind;
        b[OFF_NAME..OFF_NAME + name.len()].copy_from_slice(name.as_bytes());
        b
    }

    pub(crate) fn status(player: u8, rb_id: u32, playing: bool, bpm: u16) -> Vec<u8> {
        let mut b = base(KIND_CDJ_STATUS, 0xd4, "CDJ-3000");
        b[OFF_ST_PLAYER] = player;
        b[OFF_ST_SRC_PLAYER] = player;
        b[OFF_ST_SLOT] = 3;
        b[OFF_ST_TRACK_TYPE] = 1;
        b[OFF_ST_REKORDBOX_ID..OFF_ST_REKORDBOX_ID + 4].copy_from_slice(&rb_id.to_be_bytes());
        b[OFF_ST_PLAY_STATE] = if playing { 3 } else { 5 };
        b[OFF_ST_FLAGS] = if playing {
            FLAG_PLAYING | FLAG_ON_AIR
        } else {
            0
        };
        b[OFF_ST_PITCH..OFF_ST_PITCH + 4].copy_from_slice(&1_048_576u32.to_be_bytes());
        b[OFF_ST_BPM..OFF_ST_BPM + 2].copy_from_slice(&bpm.to_be_bytes());
        b
    }

    pub(crate) fn keepalive(player: u8) -> Vec<u8> {
        let mut b = base(KIND_KEEPALIVE, 0x36, "CDJ-3000");
        b[OFF_ANN_PLAYER] = player;
        b[OFF_ANN_MAC..OFF_ANN_MAC + 6].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
        b[OFF_ANN_IP..OFF_ANN_IP + 4].copy_from_slice(&[169, 254, 1, 10]);
        b
    }

    pub(crate) fn beat(player: u8, bpm: u16) -> Vec<u8> {
        let mut b = base(KIND_BEAT, 0x60, "CDJ-3000");
        b[OFF_BEAT_PLAYER] = player;
        b[OFF_BEAT_BPM..OFF_BEAT_BPM + 2].copy_from_slice(&bpm.to_be_bytes());
        b[OFF_BEAT_IN_BAR] = 2;
        b
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn status_e_lido() {
        let Some(Packet::Status(s)) = parse(PORT_STATUS, &status(2, 77, true, 12800)) else {
            panic!("esperava Status");
        };
        assert_eq!((s.player, s.rekordbox_id, s.slot), (2, 77, 3));
        assert!(s.playing && s.on_air && s.state.is_audible());
        assert_eq!(s.bpm, Some(128.0));
        assert!(s.pitch_percent.abs() < 1e-9);
    }

    #[test]
    fn anuncio_e_batida() {
        let Some(Packet::Announce(a)) = parse(PORT_ANNOUNCE, &keepalive(3)) else {
            panic!("esperava Announce");
        };
        assert_eq!((a.player, a.name.as_str()), (3, "CDJ-3000"));
        assert_eq!(a.ip, Ipv4Addr::new(169, 254, 1, 10));
        assert!(matches!(
            parse(PORT_BEAT, &beat(1, 12500)),
            Some(Packet::Timing(Timing::Beat { player: 1, bpm: Some(b), beat_in_bar: 2 })) if (b - 125.0).abs() < 1e-9
        ));
    }

    #[test]
    fn lixo_nunca_entra_em_panico() {
        assert!(parse(PORT_STATUS, &[]).is_none());
        assert!(parse(PORT_STATUS, b"nao e pro dj link nao e pro dj link").is_none());
        let mut curto = status(1, 1, true, 12000);
        curto.truncate(0x50);
        assert!(parse(PORT_STATUS, &curto).is_none());
        // porta errada para o tipo
        assert!(parse(PORT_BEAT, &status(1, 1, true, 12000)).is_none());
        // qualquer prefixo de um pacote válido é aceito ou recusado, nunca pânico
        let cheio = status(1, 1, true, 12000);
        for n in 0..cheio.len() {
            let _ = parse(PORT_STATUS, &cheio[..n]);
        }
    }

    #[test]
    fn bpm_sem_valor_vira_none() {
        let Some(Packet::Status(s)) = parse(PORT_STATUS, &status(1, 1, false, 0xffff)) else {
            panic!();
        };
        assert_eq!(s.bpm, None);
    }
}
