//! Playlists do pendrive a partir das **pastas** da biblioteca (spec §14.2.8).
//!
//! O DJPro ainda não tem playlists próprias; o que o DJ já organizou são as pastas. Cada pasta com
//! faixas vira uma playlist, e as pastas que têm subpastas viram pastas de playlists, como no
//! Rekordbox. A playlist "raiz" com todas as faixas continua existindo, para o DJ sempre achar tudo.

use std::collections::BTreeMap;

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
}
