//! Registro do que tocou: transforma o fluxo de estados dos players em uma lista de faixas
//! tocadas. Puro (recebe o tempo de fora), sem rede e sem relógio, então é testável.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::packet::Status;

/// Tempo mínimo com o som saindo para a faixa contar como "tocada". Evita registrar uma faixa só
/// porque passou pelo deck na hora de procurar (decisão de produto, ver `docs/PRO_DJ_LINK.md`).
pub const MIN_AUDIBLE_MS: u64 = 30_000;
/// Intervalo máximo entre dois estados do mesmo player para somar o tempo entre eles. Acima disso
/// houve silêncio na rede (cabo solto, aparelho desligado) e o tempo não é contado.
const MAX_GAP_MS: u64 = 2_000;

/// Uma faixa que tocou.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayedTrack {
    pub player: u8,
    pub source_player: u8,
    pub slot: u8,
    pub track_type: u8,
    pub rekordbox_id: u32,
    /// Quando a faixa foi vista pela primeira vez no player, em ms desde o início do registro.
    pub loaded_ms: u64,
    /// Quando o som saiu pela primeira vez.
    pub started_ms: u64,
    pub audible_ms: u64,
    /// Parte do `audible_ms` com o canal aberto no mixer (`on_air`).
    pub on_air_ms: u64,
    pub last_bpm: Option<f64>,
}

#[derive(Debug)]
struct Current {
    track: PlayedTrack,
    last_seen_ms: u64,
    last_audible: bool,
    last_on_air: bool,
    has_started: bool,
}

/// Acumula estados e entrega as faixas tocadas, na ordem em que terminaram.
#[derive(Debug)]
pub struct SetRecorder {
    min_audible_ms: u64,
    current: HashMap<u8, Current>,
    done: Vec<PlayedTrack>,
}

impl Default for SetRecorder {
    fn default() -> Self {
        Self::new(MIN_AUDIBLE_MS)
    }
}

fn same_track(a: &PlayedTrack, s: &Status) -> bool {
    a.source_player == s.source_player
        && a.slot == s.slot
        && a.rekordbox_id == s.rekordbox_id
        && a.track_type == s.track_type
}

impl SetRecorder {
    #[must_use]
    pub fn new(min_audible_ms: u64) -> Self {
        Self {
            min_audible_ms,
            current: HashMap::new(),
            done: Vec::new(),
        }
    }

    /// Registra um estado recebido em `now_ms` (ms desde o início do registro). Devolve a faixa
    /// que acabou de terminar neste player, se alguma.
    pub fn feed(&mut self, now_ms: u64, s: &Status) -> Option<PlayedTrack> {
        let has_track = s.rekordbox_id != 0 && s.track_type != 0;
        let mut finished = None;

        if let Some(cur) = self.current.get_mut(&s.player) {
            if has_track && same_track(&cur.track, s) {
                let dt = now_ms.saturating_sub(cur.last_seen_ms);
                if dt <= MAX_GAP_MS && cur.last_audible {
                    cur.track.audible_ms += dt;
                    if cur.last_on_air {
                        cur.track.on_air_ms += dt;
                    }
                }
                cur.last_seen_ms = now_ms;
                cur.last_audible = s.state.is_audible();
                cur.last_on_air = s.on_air;
                if s.bpm.is_some() {
                    cur.track.last_bpm = s.bpm;
                }
                if cur.last_audible && !cur.has_started {
                    cur.has_started = true;
                    cur.track.started_ms = now_ms;
                }
                return None;
            }
            // mudou de faixa (ou descarregou): fecha a anterior
            if let Some(old) = self.current.remove(&s.player) {
                finished = self.close(old.track);
            }
        }

        if has_track {
            let audible = s.state.is_audible();
            self.current.insert(
                s.player,
                Current {
                    track: PlayedTrack {
                        player: s.player,
                        source_player: s.source_player,
                        slot: s.slot,
                        track_type: s.track_type,
                        rekordbox_id: s.rekordbox_id,
                        loaded_ms: now_ms,
                        started_ms: if audible { now_ms } else { 0 },
                        audible_ms: 0,
                        on_air_ms: 0,
                        last_bpm: s.bpm,
                    },
                    last_seen_ms: now_ms,
                    last_audible: audible,
                    last_on_air: s.on_air,
                    has_started: audible,
                },
            );
        }
        finished
    }

    fn close(&mut self, track: PlayedTrack) -> Option<PlayedTrack> {
        if track.audible_ms >= self.min_audible_ms {
            self.done.push(track.clone());
            Some(track)
        } else {
            None
        }
    }

    /// Fecha o que ainda está carregado e devolve só as faixas que acabaram de fechar.
    pub fn close_all(&mut self) -> Vec<PlayedTrack> {
        let mut players: Vec<u8> = self.current.keys().copied().collect();
        players.sort_unstable();
        let mut closed = Vec::new();
        for p in players {
            if let Some(cur) = self.current.remove(&p)
                && let Some(t) = self.close(cur.track)
            {
                closed.push(t);
            }
        }
        closed
    }

    /// Fecha o que ainda está carregado e devolve tudo que tocou, por ordem de início.
    #[must_use]
    pub fn finish(mut self) -> Vec<PlayedTrack> {
        self.close_all();
        self.done.sort_by_key(|t| (t.started_ms, t.player));
        self.done
    }

    /// Faixas já fechadas até agora.
    #[must_use]
    pub fn played(&self) -> &[PlayedTrack] {
        &self.done
    }
}

/// Lê um arquivo de faixas tocadas (uma por linha, JSON), como o `prolink-listen` grava. Linhas em
/// branco são ignoradas.
///
/// # Errors
///
/// Se uma linha não for uma faixa tocada válida (o erro diz qual).
pub fn parse_jsonl(text: &str) -> Result<Vec<PlayedTrack>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(n, l)| serde_json::from_str(l).map_err(|e| format!("linha {}: {e}", n + 1)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::{PORT_STATUS, Packet, fixtures::status, parse};

    fn st(player: u8, id: u32, playing: bool) -> Status {
        match parse(PORT_STATUS, &status(player, id, playing, 12800)) {
            Some(Packet::Status(s)) => s,
            _ => panic!("pacote sintético inválido"),
        }
    }

    /// Alimenta `secs` segundos de estados a cada 500 ms.
    fn run(r: &mut SetRecorder, from_ms: u64, secs: u64, s: &Status) -> u64 {
        let mut t = from_ms;
        while t < from_ms + secs * 1000 {
            r.feed(t, s);
            t += 500;
        }
        t
    }

    #[test]
    fn conta_so_o_que_tocou_o_minimo() {
        let mut r = SetRecorder::default();
        let t = run(&mut r, 0, 60, &st(1, 10, true)); // toca 60 s
        let t = run(&mut r, t, 5, &st(1, 11, true)); // passa 5 s (não conta)
        let _ = run(&mut r, t, 40, &st(2, 20, true)); // outro deck
        let played = r.finish();
        let ids: Vec<u32> = played.iter().map(|p| p.rekordbox_id).collect();
        assert_eq!(ids, vec![10, 20]);
        assert!(played[0].audible_ms >= 59_000);
    }

    #[test]
    fn pausada_nao_conta_e_silencio_da_rede_nao_soma() {
        let mut r = SetRecorder::default();
        let t = run(&mut r, 0, 60, &st(1, 10, false)); // carregada e pausada
        assert_eq!(r.played().len(), 0);
        r.feed(t, &st(1, 10, true));
        r.feed(t + 600_000, &st(1, 10, true)); // 10 min sem pacote: não soma
        assert_eq!(r.finish().len(), 0);
    }

    #[test]
    fn jsonl_vai_e_volta() {
        let mut r = SetRecorder::default();
        run(&mut r, 0, 40, &st(1, 10, true));
        let played = r.finish();
        let text: String = played
            .iter()
            .map(|p| serde_json::to_string(p).unwrap() + "\n")
            .collect();
        assert_eq!(parse_jsonl(&text).unwrap(), played);
        assert!(parse_jsonl("{lixo").unwrap_err().starts_with("linha 1"));
    }

    #[test]
    fn descarregar_fecha_a_faixa() {
        let mut r = SetRecorder::default();
        let t = run(&mut r, 0, 40, &st(1, 10, true));
        let mut vazio = st(1, 0, false);
        vazio.track_type = 0;
        let fechada = r.feed(t, &vazio);
        assert_eq!(fechada.map(|f| f.rekordbox_id), Some(10));
    }
}
