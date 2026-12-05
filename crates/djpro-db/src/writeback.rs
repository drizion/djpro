//! Gravação das edições nas tags dos arquivos (spec §10.6): quais faixas estão pendentes,
//! backup das tags originais e a baixa das pendências com registro no histórico.
//!
//! O crate não conhece formatos de arquivo: quem grava de fato é `djpro-tags`.

use std::path::PathBuf;

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::{ActionId, TrackId},
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{
    Result,
    history::{NewAction, record_in},
};

/// Estado de uma faixa com edições ainda não gravadas, já com o caminho do arquivo.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingTags {
    pub id: TrackId,
    pub path: PathBuf,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub version: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<i32>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub rating: u8,
    /// A capa foi trocada/removida no DJPro: as imagens do arquivo devem mudar.
    pub artwork_edited: bool,
    /// Capa atual no banco (`None` = sem capa).
    pub artwork: Option<crate::artwork::Artwork>,
}

/// Faixas com `dirty = 1` e arquivo presente. `ids = None` pega todas.
pub fn pending_tags(conn: &Connection, ids: Option<&[TrackId]>) -> Result<Vec<PendingTags>> {
    load_tags(conn, true, ids)
}

/// Valores atuais das faixas (pendentes ou não), para copiar metadados para outro arquivo.
pub fn tags_for(conn: &Connection, ids: &[TrackId]) -> Result<Vec<PendingTags>> {
    load_tags(conn, false, Some(ids))
}

fn load_tags(
    conn: &Connection,
    dirty_only: bool,
    ids: Option<&[TrackId]>,
) -> Result<Vec<PendingTags>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path, t.title, t.artist, t.album, t.version, g.name,
            t.comment, t.year, t.bpm, t.musical_key, t.rating, t.artwork_edited, t.artwork_id
         FROM track t
         JOIN source s ON s.id = t.source_id
         LEFT JOIN genre g ON g.id = t.genre_id
         WHERE (t.dirty = 1 OR ?1 = 0) AND t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map([i32::from(dirty_only)], |r| {
        let root: String = r.get(1)?;
        let rel: String = r.get(2)?;
        Ok(PendingTags {
            id: TrackId(r.get(0)?),
            path: std::path::Path::new(&root).join(rel),
            title: r.get(3)?,
            artist: r.get(4)?,
            album: r.get(5)?,
            version: r.get(6)?,
            genre: r.get(7)?,
            comment: r.get(8)?,
            year: r.get(9)?,
            bpm: r.get(10)?,
            key: r.get(11)?,
            rating: r.get(12)?,
            artwork_edited: r.get(13)?,
            artwork: None,
        })
        .map(|row| (row, r.get::<_, Option<i64>>(14)))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (mut row, art) = row?;
        if let Some(a) = art? {
            row.artwork = crate::artwork::get(conn, djpro_core::ids::ArtworkId(a))?;
        }
        if ids.is_none_or(|ids| ids.contains(&row.id)) {
            out.push(row);
        }
    }
    Ok(out)
}

/// Nome da família do gênero de cada faixa que está num estilo (para gravar "Funk; Bruxaria"
/// nas tags, spec §11.2.4). Faixas fora de família não aparecem.
pub fn genre_families(
    conn: &Connection,
    ids: &[TrackId],
) -> Result<std::collections::HashMap<TrackId, String>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, p.name FROM track t
         JOIN genre g ON g.id = t.genre_id JOIN genre p ON p.id = g.parent_id",
    )?;
    let rows = stmt.query_map([], |r| Ok((TrackId(r.get(0)?), r.get::<_, String>(1)?)))?;
    let wanted: std::collections::HashSet<TrackId> = ids.iter().copied().collect();
    let mut out = std::collections::HashMap::new();
    for row in rows {
        let (id, name) = row?;
        if wanted.contains(&id) {
            out.insert(id, name);
        }
    }
    Ok(out)
}

/// Quantas faixas têm alterações não gravadas.
pub fn pending_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM track WHERE dirty = 1 AND status = 'ok' AND source_id NOT IN (SELECT id FROM source WHERE excluded = 1)",
        [],
        |r| r.get(0),
    )?)
}

/// Guarda o instantâneo das tags originais. Só a **primeira** vez conta: gravações seguintes
/// não sobrescrevem o backup. Devolve `true` se este chamou criou o backup.
pub fn save_original_tags(conn: &Connection, id: TrackId, blob: &[u8]) -> Result<bool> {
    let n = conn.execute(
        "INSERT OR IGNORE INTO original_tags (track_id, tags_blob) VALUES (?1, ?2)",
        params![id.0, blob],
    )?;
    Ok(n > 0)
}

/// Instantâneo das tags originais da faixa, se já houve gravação.
pub fn original_tags(conn: &Connection, id: TrackId) -> Result<Option<Vec<u8>>> {
    Ok(conn
        .query_row(
            "SELECT tags_blob FROM original_tags WHERE track_id = ?1",
            [id.0],
            |r| r.get(0),
        )
        .optional()?)
}

/// Arquivo depois da gravação: tamanho e data de modificação atuais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    pub id: TrackId,
    pub file_size: i64,
    pub mtime: i64,
}

/// Dá baixa nas pendências das faixas gravadas e registra a ação no histórico, na mesma
/// transação. Atualiza tamanho/data para o próximo escaneamento não achar que o arquivo mudou
/// por fora. `None` se não havia nada a registrar.
pub fn mark_written(
    conn: &mut Connection,
    written: &[Written],
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionId>> {
    if written.is_empty() {
        return Ok(None);
    }
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "UPDATE track SET dirty = 0, artwork_edited = 0, file_size = ?2, mtime = ?3,
                updated_at = ?4 WHERE id = ?1",
        )?;
        for w in written {
            stmt.execute(params![w.id.0, w.file_size, w.mtime, now])?;
        }
    }
    let changes: Vec<Change> = written
        .iter()
        .map(|w| Change {
            entity: Entity::Track,
            entity_id: w.id.0,
            field: "file-tags".into(),
            old_value: None,
            new_value: Some("written".into()),
        })
        .collect();
    let args = format!(r#"{{"count":{}}}"#, written.len());
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::TagWrite,
            origin,
            description_key: "history-tag-write",
            description_args_json: Some(&args),
            screen: Some("library"),
            at_unix: now,
        },
        &changes,
    )?;
    tx.commit()?;
    Ok(Some(action))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{self, Edit, Field},
        library::{ScannedTrack, ensure_source, upsert_scanned},
    };

    fn seed() -> (Connection, Vec<TrackId>) {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "D:/Musicas", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let tracks: Vec<_> = ["a.wav", "b.wav"]
            .into_iter()
            .map(|n| ScannedTrack {
                rel_path: n.into(),
                quick_hash: n.into(),
                file_size: 10,
                mtime: 1,
                format: "wav".into(),
                title: Some(n.into()),
                ..Default::default()
            })
            .collect();
        upsert_scanned(&tx, src, &tracks, 0).unwrap();
        tx.commit().unwrap();
        let ids = conn
            .prepare("SELECT id FROM track ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok(TrackId(r.get(0)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        (conn, ids)
    }

    fn edit_genre(conn: &mut Connection, ids: &[TrackId]) {
        let e = [Edit {
            field: Field::Genre,
            value: Some("House".into()),
        }];
        edit::apply(conn, ids, &e, &Origin::User, Some("library"), 5)
            .unwrap()
            .unwrap();
    }

    #[test]
    fn only_edited_tracks_are_pending_with_current_values() {
        let (mut conn, ids) = seed();
        assert_eq!(pending_tags(&conn, None).unwrap(), vec![]);
        edit_genre(&mut conn, &ids[..1]);

        let p = pending_tags(&conn, None).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].id, ids[0]);
        assert_eq!(p[0].genre.as_deref(), Some("House"));
        assert_eq!(p[0].path, std::path::Path::new("D:/Musicas").join("a.wav"));
        assert_eq!(pending_count(&conn).unwrap(), 1);
        // Filtro por ids.
        assert_eq!(pending_tags(&conn, Some(&ids[1..])).unwrap(), vec![]);
    }

    #[test]
    fn mark_written_clears_dirty_and_records_history_without_touching_undo() {
        let (mut conn, ids) = seed();
        edit_genre(&mut conn, &ids);
        let done = [Written {
            id: ids[0],
            file_size: 99,
            mtime: 77,
        }];
        let action = mark_written(&mut conn, &done, &Origin::User, 9).unwrap();
        assert!(action.is_some());

        assert_eq!(pending_count(&conn).unwrap(), 1);
        let (size, mtime): (i64, i64) = conn
            .query_row(
                "SELECT file_size, mtime FROM track WHERE id = ?1",
                [ids[0].0],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((size, mtime), (99, 77));

        // O desfazer continua sendo o da edição, não o da gravação.
        let undone = edit::undo(&mut conn, 10).unwrap().unwrap();
        assert_eq!(undone.description_key, "history-edit");
        // E desfazer depois de gravar volta a deixar a faixa pendente.
        assert_eq!(pending_count(&conn).unwrap(), 2);
        // Refazer continua disponível mesmo com a gravação registrada no meio.
        assert!(edit::redo(&mut conn, 11).unwrap().is_some());
    }

    #[test]
    fn original_tags_keep_the_first_snapshot() {
        let (conn, ids) = seed();
        assert!(original_tags(&conn, ids[0]).unwrap().is_none());
        assert!(save_original_tags(&conn, ids[0], b"primeiro").unwrap());
        assert!(!save_original_tags(&conn, ids[0], b"segundo").unwrap());
        assert_eq!(original_tags(&conn, ids[0]).unwrap().unwrap(), b"primeiro");
    }

    #[test]
    fn nothing_written_records_nothing() {
        let (mut conn, _) = seed();
        assert!(
            mark_written(&mut conn, &[], &Origin::User, 1)
                .unwrap()
                .is_none()
        );
    }
}
