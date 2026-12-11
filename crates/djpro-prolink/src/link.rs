//! Fase 3: liga o que tocou (ids do aparelho) à biblioteca e monta o histórico do set.
//!
//! Puro: quem sabe qual id do pendrive é qual faixa da biblioteca é o chamador (por exemplo
//! `djpro-device-import`, que casa por nome, tamanho e hash), entregue como função.

use serde::Serialize;

use crate::recorder::PlayedTrack;

/// O que o chamador sabe de uma faixa tocada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub title: String,
    pub artist: String,
    /// Id na biblioteca do DJPro; `None` se a faixa está no pendrive mas não na biblioteca.
    pub library_id: Option<i64>,
}

/// Uma linha do histórico do set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetEntry {
    /// Posição no set, de 1 em diante, por ordem de início do som.
    pub order: usize,
    pub played: PlayedTrack,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub library_id: Option<i64>,
}

/// Monta o set: ordena por início do som e resolve cada faixa. Faixa que `resolve` não conhece
/// (outro pendrive, CD, id que não existe) continua no set, só sem título nem ligação.
pub fn build_set(
    played: &[PlayedTrack],
    resolve: impl Fn(&PlayedTrack) -> Option<Resolved>,
) -> Vec<SetEntry> {
    let mut sorted: Vec<&PlayedTrack> = played.iter().collect();
    sorted.sort_by_key(|p| (p.started_ms, p.player));
    sorted
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let r = resolve(p);
            SetEntry {
                order: i + 1,
                played: p.clone(),
                title: r.as_ref().map(|r| r.title.clone()),
                artist: r.as_ref().map(|r| r.artist.clone()),
                library_id: r.and_then(|r| r.library_id),
            }
        })
        .collect()
}

/// Ids da biblioteca na ordem em que tocaram, sem repetir (a faixa tocada duas vezes entra uma).
#[must_use]
pub fn library_ids(set: &[SetEntry]) -> Vec<i64> {
    let mut out = Vec::new();
    for id in set.iter().filter_map(|e| e.library_id) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(player: u8, id: u32, started_ms: u64) -> PlayedTrack {
        PlayedTrack {
            player,
            source_player: player,
            slot: 3,
            track_type: 1,
            rekordbox_id: id,
            loaded_ms: started_ms,
            started_ms,
            audible_ms: 60_000,
            on_air_ms: 60_000,
            last_bpm: Some(128.0),
        }
    }

    #[test]
    fn ordena_resolve_e_nao_perde_o_que_nao_conhece() {
        let tocadas = [
            played(2, 7, 90_000),
            played(1, 5, 10_000),
            played(1, 99, 200_000),
        ];
        let set = build_set(&tocadas, |p| match p.rekordbox_id {
            5 => Some(Resolved {
                title: "A".into(),
                artist: "X".into(),
                library_id: Some(50),
            }),
            7 => Some(Resolved {
                title: "B".into(),
                artist: "Y".into(),
                library_id: None,
            }),
            _ => None,
        });
        let ordem: Vec<u32> = set.iter().map(|e| e.played.rekordbox_id).collect();
        assert_eq!(ordem, vec![5, 7, 99]);
        assert_eq!(set[0].order, 1);
        assert_eq!(set[1].title.as_deref(), Some("B"));
        assert_eq!(set[2].title, None);
        assert_eq!(library_ids(&set), vec![50]);
    }

    #[test]
    fn faixa_repetida_entra_uma_vez_na_lista_da_biblioteca() {
        let tocadas = [played(1, 5, 1), played(2, 5, 2)];
        let set = build_set(&tocadas, |_| {
            Some(Resolved {
                title: "A".into(),
                artist: "X".into(),
                library_id: Some(50),
            })
        });
        assert_eq!(set.len(), 2);
        assert_eq!(library_ids(&set), vec![50]);
    }
}
