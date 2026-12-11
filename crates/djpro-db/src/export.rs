//! Dados da exportação (spec §9): as faixas que entram e o registro da execução.
//!
//! O planejamento (pastas e nomes) fica em `djpro-export`; a cópia dos arquivos, no app. Aqui
//! ficam a consulta das faixas e o registro: uma exportação é **uma** ação `file_op` com um
//! arquivo criado por cópia, então o Ctrl+Z manda as cópias para a lixeira (e o histórico de cada
//! faixa mostra para onde ela foi exportada).

use std::path::PathBuf;

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::{ActionId, TrackId},
};
use rusqlite::{Connection, params};

use crate::{
    Result,
    history::{NewAction, record_in},
};

/// Uma faixa pronta para o planejador.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportRow {
    pub id: TrackId,
    pub path: PathBuf,
    pub rel_path: String,
    pub file_size: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub rating: u8,
    pub year: Option<i32>,
    pub version: Option<String>,
    pub album: Option<String>,
    pub comment: Option<String>,
    pub format: String,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    /// Bits por amostra (formatos sem perda).
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub duration_ms: Option<i64>,
    /// Quando entrou na biblioteca (segundos Unix).
    pub created_at: i64,
    /// Primeiro tempo do beatgrid detectado pelo módulo de BPM, em ms.
    pub first_beat_ms: Option<f64>,
}

/// O que identifica o arquivo de uma faixa da biblioteca (para casar cópias em outro lugar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFile {
    pub id: TrackId,
    pub rel_path: String,
    pub file_size: Option<i64>,
    pub quick_hash: Option<String>,
}

/// Arquivos das faixas com arquivo presente, em ordem estável.
pub fn library_files(conn: &Connection) -> Result<Vec<LibraryFile>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.rel_path, t.file_size, t.quick_hash FROM track t
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(LibraryFile {
                id: TrackId(r.get(0)?),
                rel_path: r.get(1)?,
                file_size: r.get(2)?,
                quick_hash: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Faixas com arquivo presente, em ordem estável. `ids = None` pega todas.
pub fn tracks(conn: &Connection, ids: Option<&[TrackId]>) -> Result<Vec<ExportRow>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path, coalesce(t.file_size, 0), t.title, t.artist,
            g.name, t.bpm, t.musical_key, t.rating, t.year, t.version, t.album, t.comment,
            t.format, t.bitrate, t.sample_rate, t.duration_ms, t.created_at, t.bit_depth, t.channels,
            (SELECT json_extract(CAST(a.blob AS TEXT), '$.first_beat_ms') FROM analysis_artifact a
             WHERE a.track_id = t.id AND a.module_id = 'bpm' AND a.kind = 'beatgrid')
         FROM track t
         JOIN source s ON s.id = t.source_id
         LEFT JOIN genre g ON g.id = t.genre_id
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map([], |r| {
        let root: String = r.get(1)?;
        let rel: String = r.get(2)?;
        Ok(ExportRow {
            id: TrackId(r.get(0)?),
            path: std::path::Path::new(&root).join(&rel),
            rel_path: rel,
            file_size: r.get(3)?,
            title: r.get(4)?,
            artist: r.get(5)?,
            genre: r.get(6)?,
            bpm: r.get(7)?,
            key: r.get(8)?,
            rating: r.get(9)?,
            year: r.get(10)?,
            version: r.get(11)?,
            album: r.get(12)?,
            comment: r.get(13)?,
            format: r.get(14)?,
            bitrate: r.get(15)?,
            sample_rate: r.get(16)?,
            duration_ms: r.get(17)?,
            created_at: r.get(18)?,
            bit_depth: r.get(19)?,
            channels: r.get(20)?,
            first_beat_ms: r.get(21)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        if ids.is_none_or(|ids| ids.contains(&row.id)) {
            out.push(row);
        }
    }
    Ok(out)
}

/// Registra a exportação: os arquivos criados (faixa de origem, quando há, e caminho de
/// destino) numa ação `file_op`. `description_key` diz o que foi feito ("history-export",
/// "history-rekordbox"). `None` se nada foi criado.
pub fn record_exported(
    conn: &mut Connection,
    copies: &[(Option<TrackId>, PathBuf)],
    description_key: &str,
    destination: &str,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionId>> {
    if copies.is_empty() {
        return Ok(None);
    }
    let tx = conn.transaction()?;
    let changes: Vec<Change> = copies
        .iter()
        .filter_map(|(id, dst)| {
            id.map(|id| Change {
                entity: Entity::Track,
                entity_id: id.0,
                field: "export".into(),
                old_value: None,
                new_value: Some(dst.to_string_lossy().into_owned()),
            })
        })
        .collect();
    let args = serde_json::json!({ "count": copies.len(), "destination": destination }).to_string();
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::FileOp,
            origin,
            description_key,
            description_args_json: Some(&args),
            screen: Some("export"),
            at_unix: now,
        },
        &changes,
    )?;
    {
        let mut ins = tx.prepare(
            "INSERT INTO file_op (action_id, op, dst_path, state, at) VALUES (?1, 'create', ?2, 'done', ?3)",
        )?;
        for (_, dst) in copies {
            ins.execute(params![action.0, dst.to_string_lossy(), now])?;
        }
    }
    tx.commit()?;
    Ok(Some(action))
}

/// O arquivo em `path` é uma cópia que o próprio DJPro criou numa exportação (e que não foi
/// desfeita)? Só essas podem ser trocadas numa exportação incremental.
pub fn is_our_copy(conn: &Connection, path: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM file_op f JOIN history_action a ON a.id = f.action_id
         WHERE f.op = 'create' AND f.state = 'done' AND f.dst_path = ?1
           AND a.screen = 'export')",
        [path],
        |r| r.get(0),
    )?)
}

/// Registra as cópias antigas (já na lixeira) que uma exportação incremental trocou, numa ação
/// `file_op` de lixeira: o Ctrl+Z as traz de volta. `None` se não houve troca.
pub fn record_replaced(
    conn: &mut Connection,
    trashed: &[PathBuf],
    destination: &str,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionId>> {
    if trashed.is_empty() {
        return Ok(None);
    }
    let tx = conn.transaction()?;
    let args =
        serde_json::json!({ "count": trashed.len(), "destination": destination }).to_string();
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::FileOp,
            origin,
            description_key: "history-export-replace",
            description_args_json: Some(&args),
            screen: Some("export"),
            at_unix: now,
        },
        &[],
    )?;
    {
        let mut ins = tx.prepare(
            "INSERT INTO file_op (action_id, op, src_path, state, at) VALUES (?1, 'trash', ?2, 'done', ?3)",
        )?;
        for path in trashed {
            ins.execute(params![action.0, path.to_string_lossy(), now])?;
        }
    }
    tx.commit()?;
    Ok(Some(action))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        duplicates::{action_files, next_file_action, set_files_state},
        library::{ScannedTrack, ensure_source, upsert_scanned},
    };

    fn seed() -> Connection {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |n: &str, g: &str| ScannedTrack {
            rel_path: n.into(),
            quick_hash: n.into(),
            format: "wav".into(),
            file_size: 10,
            genre: Some(g.into()),
            ..Default::default()
        };
        upsert_scanned(&tx, src, &[mk("a.wav", "House"), mk("b.wav", "Techno")], 0).unwrap();
        tx.commit().unwrap();
        conn
    }

    #[test]
    fn lists_tracks_with_genre_and_filters_by_ids() {
        let conn = seed();
        let all = tracks(&conn, None).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].genre.as_deref(), Some("House"));
        assert_eq!(all[0].path, std::path::Path::new("/m").join("a.wav"));
        assert_eq!(tracks(&conn, Some(&[TrackId(2)])).unwrap().len(), 1);
    }

    #[test]
    fn carries_beatgrid_and_technical_fields() {
        let conn = seed();
        crate::suggestions::save_artifact(
            &conn,
            TrackId(1),
            "bpm",
            "v1",
            "beatgrid",
            br#"{"first_beat_ms":25.5}"#,
        )
        .unwrap();
        let all = tracks(&conn, None).unwrap();
        assert_eq!(all[0].first_beat_ms, Some(25.5));
        assert_eq!(all[1].first_beat_ms, None);
        assert_eq!(all[0].format, "wav");
        assert!(all[0].created_at >= 0);
    }

    #[test]
    fn export_is_one_undoable_file_action_without_touching_tracks() {
        let mut conn = seed();
        let copies = vec![
            (Some(TrackId(1)), PathBuf::from("/usb/House/a.mp3")),
            (Some(TrackId(2)), PathBuf::from("/usb/Techno/b.mp3")),
        ];
        let action = record_exported(
            &mut conn,
            &copies,
            "history-export",
            "/usb",
            &Origin::User,
            5,
        )
        .unwrap()
        .unwrap();

        let files = action_files(&conn, action).unwrap();
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|f| f.op == "create" && f.track.is_none()));
        assert_eq!(files[1].path, PathBuf::from("/usb/Techno/b.mp3"));
        assert_eq!(next_file_action(&conn, false).unwrap(), Some(action));

        // Desfazer/refazer não mexe nas faixas da biblioteca.
        set_files_state(&mut conn, action, true, false, 6).unwrap();
        assert_eq!(tracks(&conn, None).unwrap().len(), 2);
        assert_eq!(next_file_action(&conn, true).unwrap(), Some(action));

        assert_eq!(
            record_exported(&mut conn, &[], "history-export", "/usb", &Origin::User, 7).unwrap(),
            None
        );
    }

    #[test]
    fn knows_its_own_copies_and_records_replaced_ones() {
        let mut conn = seed();
        let copy = PathBuf::from("/usb/House/a.mp3");
        let action = record_exported(
            &mut conn,
            &[(Some(TrackId(1)), copy.clone())],
            "history-export",
            "/usb",
            &Origin::User,
            5,
        )
        .unwrap()
        .unwrap();
        assert!(is_our_copy(&conn, "/usb/House/a.mp3").unwrap());
        assert!(!is_our_copy(&conn, "/usb/House/outro.mp3").unwrap());

        let replaced = record_replaced(
            &mut conn,
            std::slice::from_ref(&copy),
            "/usb",
            &Origin::User,
            6,
        )
        .unwrap()
        .unwrap();
        let files = action_files(&conn, replaced).unwrap();
        assert_eq!((files[0].op.as_str(), &files[0].path), ("trash", &copy));
        assert_eq!(next_file_action(&conn, false).unwrap(), Some(replaced));
        assert_eq!(
            record_replaced(&mut conn, &[], "/usb", &Origin::User, 7).unwrap(),
            None
        );

        // Exportação desfeita: a cópia não conta mais como do DJPro.
        set_files_state(&mut conn, action, true, false, 8).unwrap();
        assert!(!is_our_copy(&conn, "/usb/House/a.mp3").unwrap());
    }
}
