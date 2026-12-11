//! Estado ao vivo dos decks (fase 2): o que cada player está tocando agora, com BPM e posição.
//! Puro: recebe pacotes e o tempo de fora, não abre rede.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

use serde::Serialize;

use crate::packet::{Packet, PlayState, Status, Timing};

/// Sem estado do player por este tempo, o deck passa a "offline" (cabo solto, aparelho desligado).
pub const OFFLINE_AFTER_MS: u64 = 5_000;

/// Faixa carregada num deck (identificada pelo aparelho de origem).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TrackRef {
    pub source_player: u8,
    pub slot: u8,
    pub track_type: u8,
    pub rekordbox_id: u32,
}

/// O que se sabe de um deck.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[allow(clippy::struct_excessive_bools)] // espelha os bits do byte de flags do pacote
pub struct Deck {
    pub player: u8,
    pub name: String,
    pub ip: Option<Ipv4Addr>,
    pub track: Option<TrackRef>,
    pub state: PlayState,
    pub playing: bool,
    pub master: bool,
    pub sync: bool,
    pub on_air: bool,
    pub bpm: Option<f64>,
    pub pitch_percent: f64,
    pub beat_in_bar: u8,
    pub length_s: Option<u32>,
    /// Última posição informada pelo aparelho (só CDJ-3000 e similares mandam) e quando chegou.
    position_ms: Option<u32>,
    position_at_ms: u64,
    last_seen_ms: u64,
}

impl Deck {
    fn new(player: u8, now_ms: u64) -> Self {
        Self {
            player,
            name: String::new(),
            ip: None,
            track: None,
            state: PlayState::NoTrack,
            playing: false,
            master: false,
            sync: false,
            on_air: false,
            bpm: None,
            pitch_percent: 0.0,
            beat_in_bar: 0,
            length_s: None,
            position_ms: None,
            position_at_ms: now_ms,
            last_seen_ms: now_ms,
        }
    }

    /// Igual ao outro, ignorando só os relógios internos (mudar o horário da última mensagem não
    /// é mudança visível).
    fn same_as(&self, other: &Deck) -> bool {
        let mut a = self.clone();
        a.last_seen_ms = other.last_seen_ms;
        a.position_at_ms = other.position_at_ms;
        a == *other
    }

    /// O aparelho ainda está mandando estado?
    #[must_use]
    pub fn online(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.last_seen_ms) <= OFFLINE_AFTER_MS
    }

    /// Posição estimada em `now_ms`: a última informada mais o tempo decorrido, na velocidade do
    /// pitch, enquanto toca. `None` se o aparelho nunca informou posição.
    #[must_use]
    pub fn position_ms(&self, now_ms: u64) -> Option<u32> {
        let base = self.position_ms?;
        if !(self.playing && self.online(now_ms)) {
            return Some(base);
        }
        #[allow(clippy::cast_precision_loss)] // ms de uma sessão cabem folgados em 52 bits
        let elapsed = now_ms.saturating_sub(self.position_at_ms) as f64;
        let moved = elapsed * (1.0 + self.pitch_percent / 100.0);
        let mut pos = f64::from(base) + moved;
        if let Some(len) = self.length_s {
            pos = pos.min(f64::from(len) * 1000.0);
        }
        // Conversão segura: pos >= 0 e <= u32::MAX pelos limites acima.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Some(pos.max(0.0).min(f64::from(u32::MAX)) as u32)
    }
}

/// Todos os decks vistos na rede.
#[derive(Debug, Default)]
pub struct LiveState {
    decks: BTreeMap<u8, Deck>,
}

impl LiveState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn deck(&mut self, player: u8, now_ms: u64) -> &mut Deck {
        self.decks
            .entry(player)
            .or_insert_with(|| Deck::new(player, now_ms))
    }

    /// Aplica um pacote recebido em `now_ms`. Devolve `true` se algo visível mudou.
    pub fn apply(&mut self, now_ms: u64, packet: &Packet) -> bool {
        let before = self.decks.clone();
        match packet {
            Packet::Announce(a) => {
                let d = self.deck(a.player, now_ms);
                d.name.clone_from(&a.name);
                d.ip = Some(a.ip);
                d.last_seen_ms = now_ms;
            }
            Packet::Status(s) => self.apply_status(now_ms, s),
            Packet::Timing(Timing::Beat {
                player,
                bpm,
                beat_in_bar,
            }) => {
                let d = self.deck(*player, now_ms);
                d.last_seen_ms = now_ms;
                if bpm.is_some() {
                    d.bpm = *bpm;
                }
                d.beat_in_bar = *beat_in_bar;
            }
            Packet::Timing(Timing::Position {
                player,
                length_s,
                position_ms,
            }) => {
                let d = self.deck(*player, now_ms);
                d.last_seen_ms = now_ms;
                d.length_s = Some(*length_s);
                d.position_ms = Some(*position_ms);
                d.position_at_ms = now_ms;
            }
        }
        self.decks.len() != before.len()
            || self
                .decks
                .iter()
                .any(|(k, d)| before.get(k).is_none_or(|b| !d.same_as(b)))
    }

    fn apply_status(&mut self, now_ms: u64, s: &Status) {
        let d = self.deck(s.player, now_ms);
        d.last_seen_ms = now_ms;
        if d.name.is_empty() {
            d.name.clone_from(&s.name);
        }
        let track = (s.rekordbox_id != 0 && s.track_type != 0).then_some(TrackRef {
            source_player: s.source_player,
            slot: s.slot,
            track_type: s.track_type,
            rekordbox_id: s.rekordbox_id,
        });
        if d.track != track {
            // faixa nova: posição e duração antigas não valem mais
            d.position_ms = None;
            d.length_s = None;
        }
        d.track = track;
        d.state = s.state;
        d.playing = s.playing;
        d.master = s.master;
        d.sync = s.sync;
        d.on_air = s.on_air;
        d.bpm = s.bpm;
        d.pitch_percent = s.pitch_percent;
        d.beat_in_bar = s.beat_in_bar;
    }

    /// Decks em ordem de número de player.
    pub fn decks(&self) -> impl Iterator<Item = &Deck> {
        self.decks.values()
    }

    #[must_use]
    pub fn get(&self, player: u8) -> Option<&Deck> {
        self.decks.get(&player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::{PORT_BEAT, PORT_STATUS, fixtures, parse};

    fn pk(port: u16, b: &[u8]) -> Packet {
        parse(port, b).unwrap()
    }

    #[test]
    fn status_preenche_o_deck_e_so_avisa_quando_muda() {
        let mut l = LiveState::new();
        let p = pk(PORT_STATUS, &fixtures::status(2, 99, true, 12800));
        assert!(l.apply(0, &p));
        assert!(!l.apply(100, &p));
        let d = l.get(2).unwrap();
        assert_eq!(d.track.unwrap().rekordbox_id, 99);
        assert_eq!(d.bpm, Some(128.0));
        assert!(d.playing && d.online(1000) && !d.online(10_000));
    }

    #[test]
    fn posicao_avanca_com_o_pitch_e_para_na_duracao() {
        let mut l = LiveState::new();
        l.apply(0, &pk(PORT_STATUS, &fixtures::status(1, 5, true, 12000)));
        l.apply(
            0,
            &Packet::Timing(Timing::Position {
                player: 1,
                length_s: 10,
                position_ms: 1000,
            }),
        );
        let d = l.get(1).unwrap();
        assert_eq!(d.position_ms(2000), Some(3000));
        assert_eq!(d.position_ms(4000), Some(5000));
        // o aparelho some: não extrapola
        assert_eq!(d.position_ms(60_000), Some(1000));
    }

    #[test]
    fn trocar_de_faixa_zera_a_posicao() {
        let mut l = LiveState::new();
        l.apply(0, &pk(PORT_STATUS, &fixtures::status(1, 5, true, 12000)));
        l.apply(
            0,
            &Packet::Timing(Timing::Position {
                player: 1,
                length_s: 10,
                position_ms: 500,
            }),
        );
        l.apply(100, &pk(PORT_STATUS, &fixtures::status(1, 6, true, 12000)));
        assert_eq!(l.get(1).unwrap().position_ms(100), None);
    }

    #[test]
    fn batida_atualiza_bpm_e_compasso() {
        let mut l = LiveState::new();
        l.apply(0, &pk(PORT_BEAT, &fixtures::beat(3, 12500)));
        let d = l.get(3).unwrap();
        assert_eq!((d.bpm, d.beat_in_bar), (Some(125.0), 2));
    }
}
