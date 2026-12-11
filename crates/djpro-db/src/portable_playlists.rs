//! Playlists no pacote portátil (spec §7.9): playlists manuais, pastas e listas inteligentes
//! levadas para outra biblioteca. As faixas são referidas pelo **índice da entrada** do manifesto
//! (que o casa pela assinatura), nunca pelo id do banco de origem.
//!
//! Importar nunca apaga nem troca nada: uma playlist com o mesmo nome no mesmo lugar é reaproveitada
//! (só ganha as faixas que faltam) e cada criação é uma ação do histórico, desfazível.

use std::collections::HashMap;

use djpro_core::ids::TrackId;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::{Result, manual_playlists, playlists};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Folder,
    Manual,
    Smart,
}

/// Uma playlist do pacote. Os itens vêm em ordem tal que a pasta-mãe sempre aparece antes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub kind: Kind,
    /// Posição da pasta-mãe na mesma lista (`None` = raiz).
    #[serde(default)]
    pub parent: Option<usize>,
    /// Filtro (JSON) das listas inteligentes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Entradas do manifesto, na ordem da playlist.
    #[serde(default)]
    pub tracks: Vec<usize>,
}

/// Lê as playlists. `entry_of` liga o id local de uma faixa ao índice da entrada do manifesto;
/// faixas sem entrada (sem assinatura) ficam de fora.
#[allow(clippy::implicit_hasher)]
pub fn export(conn: &Connection, entry_of: &HashMap<TrackId, usize>) -> Result<Vec<Item>> {
    let all = manual_playlists::list(conn)?;
    let mut items: Vec<Item> = Vec::new();
    // Largura: raízes primeiro, depois filhos; garante pai antes do filho.
    let mut queue: Vec<(Option<i64>, Option<usize>)> = vec![(None, None)];
    while let Some((parent_db, parent_idx)) = queue.pop() {
        let mut children: Vec<_> = all.iter().filter(|p| p.parent_id == parent_db).collect();
        children.sort_by(|a, b| a.name.cmp(&b.name));
        for p in children {
            let tracks = if p.is_folder {
                Vec::new()
            } else {
                manual_playlists::track_ids(conn, p.id)?
                    .into_iter()
                    .filter_map(|t| entry_of.get(&TrackId(t)).copied())
                    .collect()
            };
            items.push(Item {
                name: p.name.clone(),
                kind: if p.is_folder {
                    Kind::Folder
                } else {
                    Kind::Manual
                },
                parent: parent_idx,
                query: None,
                tracks,
            });
            if p.is_folder {
                queue.push((Some(p.id), Some(items.len() - 1)));
            }
        }
    }
    for s in playlists::list(conn)? {
        items.push(Item {
            name: s.name,
            kind: Kind::Smart,
            parent: None,
            query: Some(s.query),
            tracks: Vec::new(),
        });
    }
    Ok(items)
}

/// O que a importação fez.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub created: usize,
    /// Já existia uma com o mesmo nome no mesmo lugar (reaproveitada).
    pub reused: usize,
    pub tracks_added: usize,
    /// Faixas da playlist sem par na biblioteca (ficam de fora, a playlist é criada mesmo assim).
    pub tracks_missing: usize,
    /// Listas inteligentes que não puderam ser criadas (filtro que esta versão não entende).
    pub skipped: usize,
}

fn existing(
    conn: &Connection,
    name: &str,
    parent: Option<i64>,
    smart: bool,
) -> Result<Option<i64>> {
    let sql = if smart {
        "SELECT id FROM playlist WHERE name = ?1 AND parent_id IS ?2 AND smart_query IS NOT NULL"
    } else {
        "SELECT id FROM playlist WHERE name = ?1 AND parent_id IS ?2 AND smart_query IS NULL"
    };
    match conn.query_row(sql, params![name, parent], |r| r.get(0)) {
        Ok(id) => Ok(Some(id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Recria as playlists. `track_of` liga o índice da entrada do manifesto à faixa local.
#[allow(clippy::implicit_hasher)]
pub fn import(
    conn: &mut Connection,
    items: &[Item],
    track_of: &HashMap<usize, TrackId>,
    now: i64,
) -> Result<ImportReport> {
    let mut report = ImportReport::default();
    let mut local: Vec<Option<i64>> = Vec::with_capacity(items.len());
    for item in items {
        // Pai ausente (pacote malformado ou pasta que falhou): vai para a raiz.
        let parent = item.parent.and_then(|p| local.get(p).copied().flatten());
        let smart = item.kind == Kind::Smart;
        let id = if let Some(id) = existing(conn, &item.name, parent, smart)? {
            report.reused += 1;
            Some(id)
        } else if smart {
            match playlists::create(conn, &item.name, item.query.as_deref().unwrap_or(""), now) {
                Ok((id, _)) => {
                    report.created += 1;
                    Some(id)
                }
                Err(crate::Error::Invalid { .. }) => {
                    report.skipped += 1;
                    None
                }
                Err(e) => return Err(e),
            }
        } else {
            let (id, _) =
                manual_playlists::create(conn, &item.name, parent, item.kind == Kind::Folder, now)?;
            report.created += 1;
            Some(id)
        };
        if let (Some(id), Kind::Manual) = (id, item.kind) {
            let mut ids = Vec::new();
            for e in &item.tracks {
                if let Some(t) = track_of.get(e) {
                    ids.push(t.0);
                } else {
                    report.tracks_missing += 1;
                }
            }
            let before = manual_playlists::track_ids(conn, id)?.len();
            manual_playlists::add_tracks(conn, id, &ids, now)?;
            report.tracks_added += manual_playlists::track_ids(conn, id)?.len() - before;
        }
        local.push(id);
    }
    Ok(report)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        crate::open_in_memory().unwrap()
    }

    fn track(c: &Connection, n: i64) -> TrackId {
        c.execute(
            "INSERT OR IGNORE INTO source (id, root_path) VALUES (1, '/m')",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO track (id, source_id, rel_path, format, created_at, updated_at, file_size)
             VALUES (?1, 1, ?2, 'mp3', 0, 0, 1)",
            params![n, format!("{n}.mp3")],
        )
        .unwrap();
        TrackId(n)
    }

    #[test]
    fn ida_e_volta_mantem_pastas_ordem_e_listas_inteligentes() {
        let mut a = conn();
        let (t1, t2, t3) = (track(&a, 1), track(&a, 2), track(&a, 3));
        let (folder, _) = manual_playlists::create(&mut a, "Sets", None, true, 1).unwrap();
        let (pl, _) =
            manual_playlists::create(&mut a, "Aquecimento", Some(folder), false, 2).unwrap();
        manual_playlists::add_tracks(&mut a, pl, &[t3.0, t1.0, t2.0], 3).unwrap();
        playlists::create(&mut a, "Tudo", "{}", 4).unwrap();

        let entry_of: HashMap<_, _> = [(t1, 0), (t2, 1), (t3, 2)].into();
        let items = export(&a, &entry_of).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].kind, Kind::Folder);
        assert_eq!(items[1].parent, Some(0));
        assert_eq!(items[1].tracks, vec![2, 0, 1]);
        assert_eq!(items[2].kind, Kind::Smart);

        // Biblioteca nova: faixas com outros ids; a entrada 1 não tem par.
        let mut b = conn();
        let (n1, n3) = (track(&b, 10), track(&b, 30));
        let track_of: HashMap<_, _> = [(0, n1), (2, n3)].into();
        let r = import(&mut b, &items, &track_of, 9).unwrap();
        assert_eq!((r.created, r.tracks_added, r.tracks_missing), (3, 2, 1));
        let again = import(&mut b, &items, &track_of, 10).unwrap();
        assert_eq!((again.created, again.reused, again.tracks_added), (0, 3, 0));
        let lists = manual_playlists::list(&b).unwrap();
        let pl_b = lists.iter().find(|p| p.name == "Aquecimento").unwrap();
        assert_eq!(
            manual_playlists::track_ids(&b, pl_b.id).unwrap(),
            vec![30, 10]
        );
    }
}
