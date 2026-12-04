//! Capas (spec §10.5): registro das imagens do cache e leitura da capa embutida nas faixas.
//!
//! As imagens são deduplicadas pelo hash do conteúdo: 300 faixas do mesmo álbum apontam para a
//! mesma linha de `artwork`. Os arquivos ficam em `<cache>/artwork/` ([`file_name`],
//! [`thumb_name`]); quem lê e escreve os bytes é o app (com `djpro_tags::artwork`).
//!
//! Trocar a capa de uma faixa é uma edição comum (`edit::Field::Artwork`, com histórico e
//! desfazer). Ler a capa embutida ([`mark_checked`]) não é edição: só preenche o que o arquivo
//! já tem, como o escaneamento faz com os outros metadados.

use std::path::PathBuf;

use djpro_core::ids::{ArtworkId, TrackId};
use rusqlite::{Connection, OptionalExtension, params};

use crate::Result;

/// Pasta das imagens dentro do cache da área de trabalho.
pub const DIR: &str = "artwork";

/// Uma imagem registrada.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Artwork {
    pub id: ArtworkId,
    pub hash: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
}

/// Nome do arquivo da imagem completa no cache.
pub fn file_name(hash: &str, mime: &str) -> String {
    let ext = match mime {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    };
    format!("{hash}.{ext}")
}

/// Nome da miniatura no cache.
pub fn thumb_name(hash: &str) -> String {
    format!("{hash}.thumb.jpg")
}

/// Registra a imagem (ou devolve a que já existe com o mesmo hash).
pub fn upsert(
    conn: &Connection,
    hash: &str,
    mime: &str,
    width: u32,
    height: u32,
) -> Result<Artwork> {
    conn.execute(
        "INSERT OR IGNORE INTO artwork (hash, width, height, mime, thumb_path)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            hash,
            width,
            height,
            mime,
            format!("{DIR}/{}", thumb_name(hash))
        ],
    )?;
    let id: i64 = conn.query_row("SELECT id FROM artwork WHERE hash = ?1", [hash], |r| {
        r.get(0)
    })?;
    Ok(get(conn, ArtworkId(id))?.unwrap_or(Artwork {
        id: ArtworkId(id),
        hash: hash.to_owned(),
        mime: mime.to_owned(),
        width,
        height,
    }))
}

/// Uma imagem pelo id.
pub fn get(conn: &Connection, id: ArtworkId) -> Result<Option<Artwork>> {
    Ok(conn
        .query_row(
            "SELECT id, hash, coalesce(mime, 'image/jpeg'), coalesce(width, 0), coalesce(height, 0)
             FROM artwork WHERE id = ?1",
            [id.0],
            |r| {
                Ok(Artwork {
                    id: ArtworkId(r.get(0)?),
                    hash: r.get(1)?,
                    mime: r.get(2)?,
                    width: r.get(3)?,
                    height: r.get(4)?,
                })
            },
        )
        .optional()?)
}

/// Uma imagem pelo hash.
pub fn by_hash(conn: &Connection, hash: &str) -> Result<Option<Artwork>> {
    let id: Option<i64> = conn
        .query_row("SELECT id FROM artwork WHERE hash = ?1", [hash], |r| {
            r.get(0)
        })
        .optional()?;
    id.map_or(Ok(None), |id| get(conn, ArtworkId(id)))
}

/// Capa atual de cada faixa (as sem capa ficam de fora).
pub fn for_tracks(conn: &Connection, ids: &[TrackId]) -> Result<Vec<(TrackId, Artwork)>> {
    let mut out = Vec::new();
    let mut stmt = conn.prepare_cached("SELECT artwork_id FROM track WHERE id = ?1")?;
    for &id in ids {
        let art: Option<Option<i64>> = stmt.query_row([id.0], |r| r.get(0)).optional()?;
        if let Some(a) = art.flatten().map(ArtworkId)
            && let Some(a) = get(conn, a)?
        {
            out.push((id, a));
        }
    }
    Ok(out)
}

/// Faixas cuja capa embutida ainda não foi lida, com o caminho do arquivo.
pub fn pending(conn: &Connection) -> Result<Vec<(TrackId, PathBuf)>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path FROM track t JOIN source s ON s.id = t.source_id
         WHERE t.artwork_checked = 0 AND t.status = 'ok' AND s.excluded = 0
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map([], |r| {
        let root: String = r.get(1)?;
        let rel: String = r.get(2)?;
        Ok((TrackId(r.get(0)?), std::path::Path::new(&root).join(rel)))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Quantas faixas já tiveram a capa lida, e o total (para o andamento).
pub fn coverage(conn: &Connection) -> Result<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT coalesce(sum(t.artwork_checked), 0), count(*) FROM track t
         JOIN source s ON s.id = t.source_id WHERE t.status = 'ok' AND s.excluded = 0",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Registra o resultado da leitura da capa embutida. Só preenche faixas sem capa que o usuário
/// não editou: uma troca feita no DJPro (mesmo ainda não gravada) vale mais que o arquivo.
/// Não é uma edição (não entra no histórico nem deixa a faixa pendente).
pub fn mark_checked(conn: &mut Connection, items: &[(TrackId, Option<ArtworkId>)]) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE track SET artwork_checked = 1,
                artwork_id = CASE WHEN artwork_id IS NULL AND artwork_edited = 0 THEN ?2
                                  ELSE artwork_id END
             WHERE id = ?1",
        )?;
        for (id, art) in items {
            stmt.execute(params![id.0, art.map(|a| a.0)])?;
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{self, Edit, Field},
        library::{ScannedTrack, ensure_source, upsert_scanned},
        query::tracks_by_ids,
    };
    use djpro_core::history::Origin;

    fn seed(n: usize) -> (Connection, Vec<TrackId>) {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tracks: Vec<_> = (0..n)
            .map(|i| ScannedTrack {
                rel_path: format!("{i}.mp3"),
                quick_hash: format!("{i}"),
                format: "mp3".into(),
                ..Default::default()
            })
            .collect();
        let tx = conn.transaction().unwrap();
        upsert_scanned(&tx, src, &tracks, 0).unwrap();
        tx.commit().unwrap();
        let ids = (1..=i64::try_from(n).unwrap()).map(TrackId).collect();
        (conn, ids)
    }

    #[test]
    fn changing_the_cover_is_an_undoable_batch_edit() {
        let (mut conn, ids) = seed(2);
        let art = upsert(&conn, "h1", "image/jpeg", 800, 800).unwrap();
        let set = |v: Option<String>| {
            [Edit {
                field: Field::Artwork,
                value: v,
            }]
        };
        let a = edit::apply(
            &mut conn,
            &ids,
            &set(Some(art.id.0.to_string())),
            &Origin::User,
            None,
            1,
        )
        .unwrap()
        .unwrap();
        assert_eq!(a.tracks.len(), 2, "uma ação para as duas faixas");
        let rows = tracks_by_ids(&conn, &ids).unwrap();
        assert!(
            rows.iter()
                .all(|r| r.artwork.as_deref() == Some("h1") && r.dirty)
        );
        let pend = crate::writeback::pending_tags(&conn, None).unwrap();
        assert!(
            pend.iter()
                .all(|p| p.artwork_edited && p.artwork.as_ref().is_some_and(|a| a.hash == "h1"))
        );

        edit::undo(&mut conn, 2).unwrap().unwrap();
        assert!(
            tracks_by_ids(&conn, &ids)
                .unwrap()
                .iter()
                .all(|r| r.artwork.is_none())
        );
        // Remover (valor vazio) também é edição; id inválido é recusado.
        edit::redo(&mut conn, 3).unwrap().unwrap();
        edit::apply(&mut conn, &ids[..1], &set(None), &Origin::User, None, 4)
            .unwrap()
            .unwrap();
        assert_eq!(tracks_by_ids(&conn, &ids[..1]).unwrap()[0].artwork, None);
        assert!(
            edit::apply(
                &mut conn,
                &ids,
                &set(Some("x".into())),
                &Origin::User,
                None,
                5
            )
            .is_err()
        );

        // Depois de gravar nos arquivos, a capa não fica mais marcada como editada.
        crate::writeback::mark_written(
            &mut conn,
            &[crate::writeback::Written {
                id: ids[0],
                file_size: 1,
                mtime: 1,
            }],
            &Origin::User,
            6,
        )
        .unwrap();
        let p = crate::writeback::tags_for(&conn, &ids[..1]).unwrap();
        assert!(!p[0].artwork_edited);
    }

    #[test]
    fn same_image_is_stored_once() {
        let (conn, _) = seed(0);
        let a = upsert(&conn, "abc", "image/png", 10, 10).unwrap();
        let b = upsert(&conn, "abc", "image/png", 10, 10).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(by_hash(&conn, "abc").unwrap().unwrap().mime, "image/png");
        assert_eq!(file_name("abc", "image/png"), "abc.png");
        assert_eq!(thumb_name("abc"), "abc.thumb.jpg");
    }

    #[test]
    fn embedded_cover_fills_only_untouched_tracks_and_is_not_an_edit() {
        let (mut conn, ids) = seed(3);
        assert_eq!(pending(&conn).unwrap().len(), 3);
        let art = upsert(&conn, "h1", "image/jpeg", 500, 500).unwrap();
        let mine = upsert(&conn, "h2", "image/jpeg", 800, 800).unwrap();

        // O usuário escolheu outra capa para a faixa 2 antes da leitura terminar.
        edit::apply(
            &mut conn,
            &ids[1..2],
            &[Edit {
                field: Field::Artwork,
                value: Some(mine.id.0.to_string()),
            }],
            &Origin::User,
            None,
            1,
        )
        .unwrap()
        .unwrap();

        mark_checked(
            &mut conn,
            &[
                (ids[0], Some(art.id)),
                (ids[1], Some(art.id)),
                (ids[2], None),
            ],
        )
        .unwrap();
        assert_eq!(pending(&conn).unwrap(), Vec::new());
        assert_eq!(coverage(&conn).unwrap(), (3, 3));

        let rows = tracks_by_ids(&conn, &ids).unwrap();
        assert_eq!(rows[0].artwork.as_deref(), Some("h1"));
        assert!(!rows[0].dirty, "ler a capa do arquivo não é edição");
        assert_eq!(
            rows[1].artwork.as_deref(),
            Some("h2"),
            "a escolha do usuário fica"
        );
        assert_eq!(rows[2].artwork, None);

        let got = for_tracks(&conn, &ids).unwrap();
        assert_eq!(got.len(), 2);

        // Arquivo mudou por fora: o escaneamento manda ler de novo.
        let tx = conn.transaction().unwrap();
        let src: i64 = tx
            .query_row("SELECT id FROM source", [], |r| r.get(0))
            .unwrap();
        upsert_scanned(
            &tx,
            src,
            &[ScannedTrack {
                rel_path: "0.mp3".into(),
                quick_hash: "0b".into(),
                format: "mp3".into(),
                ..Default::default()
            }],
            2,
        )
        .unwrap();
        tx.commit().unwrap();
        assert_eq!(
            pending(&conn).unwrap(),
            vec![(ids[0], PathBuf::from("/m").join("0.mp3"))]
        );
    }
}
