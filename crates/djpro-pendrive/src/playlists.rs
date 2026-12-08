//! Playlists do pendrive a partir das **pastas** da biblioteca (spec §14.2.8).
//!
//! Cada pasta com faixas vira uma playlist, e as pastas que têm subpastas viram pastas de playlists,
//! como no Rekordbox. A playlist "raiz" com todas as faixas continua existindo, para o DJ sempre
//! achar tudo. As playlists e pastas que o DJ criou no DJPro entram depois, pelo [`with_manual`].

use std::collections::{BTreeMap, BTreeSet};

use crate::model::ExportPlaylist;

/// Uma faixa e a pasta (relativa à fonte) onde ela está.
#[derive(Debug, Clone, Copy)]
pub struct FolderTrack<'a> {
    /// Id da faixa no pendrive ([`crate::model::ExportTrack::id`]).
    pub id: u32,
    /// Caminho relativo à fonte, com `/` ou `\`.
    pub rel_path: &'a str,
}

#[derive(Default)]
struct Node {
    tracks: Vec<u32>,
    children: BTreeMap<String, Node>,
}

/// Monta as playlists: uma com todas as faixas (`all_name`) e a árvore das pastas.
///
/// Faixas soltas na raiz da fonte só aparecem na playlist com todas. Uma pasta que tem faixas **e**
/// subpastas vira uma pasta de playlists com uma playlist de mesmo nome para as faixas dela.
/// Ordem estável: por nome, sem diferenciar maiúsculas.
#[must_use]
pub fn from_folders(all_name: &str, tracks: &[FolderTrack<'_>]) -> Vec<ExportPlaylist> {
    let mut root = Node::default();
    for t in tracks {
        let mut parts: Vec<&str> = t
            .rel_path
            .split(['/', '\\'])
            .filter(|p| !p.is_empty())
            .collect();
        parts.pop(); // o nome do arquivo
        let mut node = &mut root;
        for p in parts {
            node = node.children.entry(p.to_owned()).or_default();
        }
        node.tracks.push(t.id);
    }

    let mut out = vec![ExportPlaylist {
        id: 1,
        parent_id: 0,
        name: all_name.to_owned(),
        is_folder: false,
        track_ids: tracks.iter().map(|t| t.id).collect(),
    }];
    let mut next = 2;
    emit(&root, 0, &mut next, &mut out);
    out
}

fn emit(node: &Node, parent: u32, next: &mut u32, out: &mut Vec<ExportPlaylist>) {
    let mut kids: Vec<(&String, &Node)> = node.children.iter().collect();
    kids.sort_by_key(|(name, _)| name.to_lowercase());
    for (name, child) in kids {
        let id = *next;
        *next += 1;
        if child.children.is_empty() {
            out.push(ExportPlaylist {
                id,
                parent_id: parent,
                name: name.clone(),
                is_folder: false,
                track_ids: child.tracks.clone(),
            });
            continue;
        }
        out.push(ExportPlaylist {
            id,
            parent_id: parent,
            name: name.clone(),
            is_folder: true,
            track_ids: Vec::new(),
        });
        if !child.tracks.is_empty() {
            let own = *next;
            *next += 1;
            out.push(ExportPlaylist {
                id: own,
                parent_id: id,
                name: name.clone(),
                is_folder: false,
                track_ids: child.tracks.clone(),
            });
        }
        emit(child, id, next, out);
    }
}

/// Playlist ou pasta criada pelo DJ no DJPro, com as faixas já em ids do pendrive.
#[derive(Debug, Clone)]
pub struct ManualItem {
    /// Id no banco (só para ligar filhas à pasta).
    pub id: i64,
    /// Pasta de playlists que contém este item; `None` (ou uma pasta que não veio) = raiz.
    pub parent_id: Option<i64>,
    pub name: String,
    pub is_folder: bool,
    /// Ids de [`crate::model::ExportTrack::id`], na ordem da playlist.
    pub track_ids: Vec<u32>,
}

/// Junta as playlists e pastas do DJ às geradas das pastas da biblioteca.
///
/// Elas ficam depois das demais, com ids novos e a hierarquia que o DJ montou (pais antes dos
/// filhos). Se o nome repete o de uma irmã (por exemplo uma pasta da biblioteca também chamada
/// "House"), ganha " (2)", " (3)"… para o DJ distinguir no aparelho.
#[must_use]
pub fn with_manual(mut base: Vec<ExportPlaylist>, manual: &[ManualItem]) -> Vec<ExportPlaylist> {
    let mut next = base.iter().map(|p| p.id).max().unwrap_or(0) + 1;
    let mut used: BTreeSet<(u32, String)> = base
        .iter()
        .map(|p| (p.parent_id, p.name.to_lowercase()))
        .collect();
    let known: BTreeSet<i64> = manual.iter().map(|m| m.id).collect();
    let mut ids: BTreeMap<i64, u32> = BTreeMap::new();
    // Largura primeiro por níveis: um item só entra depois da pasta dele.
    let mut level: Vec<&ManualItem> = manual
        .iter()
        .filter(|m| m.parent_id.is_none_or(|p| !known.contains(&p)))
        .collect();
    while !level.is_empty() {
        let mut following = Vec::new();
        for m in level {
            let parent = m.parent_id.and_then(|p| ids.get(&p).copied()).unwrap_or(0);
            let mut name = m.name.clone();
            let mut n = 2;
            while !used.insert((parent, name.to_lowercase())) {
                name = format!("{} ({n})", m.name);
                n += 1;
            }
            let id = next;
            next += 1;
            ids.insert(m.id, id);
            base.push(ExportPlaylist {
                id,
                parent_id: parent,
                name,
                is_folder: m.is_folder,
                track_ids: if m.is_folder {
                    Vec::new()
                } else {
                    m.track_ids.clone()
                },
            });
            following.extend(manual.iter().filter(|c| c.parent_id == Some(m.id)));
        }
        level = following;
    }
    base
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn t(id: u32, p: &str) -> FolderTrack<'_> {
        FolderTrack { id, rel_path: p }
    }

    #[test]
    fn root_playlist_has_everything_and_loose_files_stay_there() {
        let p = from_folders("DJPro", &[t(1, "solta.mp3"), t(2, "House/a.mp3")]);
        assert_eq!(p[0].track_ids, vec![1, 2]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].name, "House");
        assert!(!p[1].is_folder);
        assert_eq!(p[1].track_ids, vec![2]);
    }

    #[test]
    fn nested_folders_become_folder_and_playlists() {
        let p = from_folders(
            "DJPro",
            &[
                t(1, r"Sets\2026\a.mp3"),
                t(2, "Sets/b.mp3"),
                t(3, "Sets/2026/c.mp3"),
            ],
        );
        let sets = p.iter().find(|x| x.name == "Sets" && x.is_folder).unwrap();
        let own = p.iter().find(|x| x.name == "Sets" && !x.is_folder).unwrap();
        assert_eq!(own.parent_id, sets.id);
        assert_eq!(own.track_ids, vec![2]);
        let y = p.iter().find(|x| x.name == "2026").unwrap();
        assert_eq!(y.parent_id, sets.id);
        assert_eq!(y.track_ids, vec![1, 3]);
    }

    #[test]
    fn ids_are_unique_and_parents_come_first() {
        let p = from_folders(
            "X",
            &[t(1, "b/c/d/e.mp3"), t(2, "a/f.mp3"), t(3, "b/g.mp3")],
        );
        let mut seen = std::collections::BTreeSet::new();
        for x in &p {
            assert!(x.parent_id == 0 || seen.contains(&x.parent_id));
            assert!(seen.insert(x.id));
        }
        assert_eq!(p[1].name, "a");
    }

    fn item(id: i64, parent: Option<i64>, name: &str, folder: bool, tracks: &[u32]) -> ManualItem {
        ManualItem {
            id,
            parent_id: parent,
            name: name.into(),
            is_folder: folder,
            track_ids: tracks.to_vec(),
        }
    }

    #[test]
    fn manual_playlists_follow_the_folder_ones_with_the_dj_hierarchy() {
        let base = from_folders("DJPro", &[t(1, "House/a.mp3"), t(2, "b.mp3")]);
        let top = base.iter().map(|p| p.id).max().unwrap();
        // Filha vem antes da pasta na lista: a pasta ainda assim entra primeiro.
        let p = with_manual(
            base.clone(),
            &[
                item(11, Some(10), "Sexta", false, &[2, 1]),
                item(10, None, "Sets", true, &[9]),
                item(12, None, "Aquecimento", false, &[1]),
            ],
        );
        assert_eq!(&p[..base.len()], base.as_slice(), "as das pastas não mudam");
        let sets = p.iter().find(|x| x.name == "Sets").unwrap();
        assert!(sets.is_folder && sets.id > top && sets.parent_id == 0);
        assert!(sets.track_ids.is_empty(), "pasta não leva faixas");
        let friday = p.iter().find(|x| x.name == "Sexta").unwrap();
        assert_eq!(
            (friday.parent_id, friday.track_ids.clone()),
            (sets.id, vec![2, 1])
        );
        let mut seen = BTreeSet::new();
        for x in &p {
            assert!(x.parent_id == 0 || seen.contains(&x.parent_id));
            assert!(seen.insert(x.id), "ids únicos");
        }
    }

    #[test]
    fn repeated_names_among_siblings_get_a_suffix() {
        let base = from_folders("DJPro", &[t(1, "House/a.mp3")]);
        let p = with_manual(
            base,
            &[
                item(1, None, "house", false, &[1]),
                item(2, None, "House", false, &[1]),
            ],
        );
        let names: Vec<&str> = p.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["DJPro", "House", "house (2)", "House (3)"]);
    }

    #[test]
    fn orphans_go_to_the_root() {
        let p = with_manual(Vec::new(), &[item(5, Some(99), "Solta", false, &[1])]);
        assert_eq!((p.len(), p[0].parent_id, p[0].id), (1, 0, 1));
    }
}
