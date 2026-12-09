//! Conversão de áudio (spec §8): quais faixas converter e o registro do resultado.
//!
//! A conversão em si (LAME) fica em `djpro-audio`. Aqui ficam a escolha dos candidatos e o
//! registro: cada MP3 novo vira uma faixa da biblioteca ligada à original (`derived_from`),
//! com os mesmos metadados, e o lote inteiro é **uma** ação `file_op` do histórico (desfazer
//! manda os MP3 criados para a lixeira; refazer os traz de volta).

use std::path::PathBuf;

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::{ActionId, TrackId},
};
use rusqlite::{Connection, params};

use crate::{
    Result,
    history::{NewAction, record_in},
    library::{ScannedTrack, upsert_scanned},
};

/// Bytes por milissegundo de um MP3 320 kbps CBR (320 000 / 8 / 1000).
const MP3_320_BYTES_PER_MS: i64 = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: TrackId,
    pub source_id: i64,
    pub root: PathBuf,
    pub rel_path: String,
    pub path: PathBuf,
    pub format: String,
    pub file_size: i64,
    pub duration_ms: Option<i64>,
}

/// Faixas de `formats` (ex.: `wav`) que ainda não têm versão convertida na biblioteca, e
/// quantas já têm. `ids` limita a essas faixas.
pub fn candidates(
    conn: &Connection,
    formats: &[String],
    ids: Option<&[TrackId]>,
) -> Result<(Vec<Candidate>, usize)> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.source_id, s.root_path, t.rel_path, t.format, coalesce(t.file_size, 0),
            t.duration_ms,
            EXISTS (SELECT 1 FROM track d WHERE d.derived_from = t.id AND d.status = 'ok')
         FROM track t JOIN source s ON s.id = t.source_id
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1) ORDER BY t.id",
    )?;
    let rows = stmt.query_map([], |r| {
        let root: String = r.get(2)?;
        let rel: String = r.get(3)?;
        Ok((
            Candidate {
                id: TrackId(r.get(0)?),
                source_id: r.get(1)?,
                path: std::path::Path::new(&root).join(&rel),
                root: PathBuf::from(root),
                rel_path: rel,
                format: r.get(4)?,
                file_size: r.get(5)?,
                duration_ms: r.get(6)?,
            },
            r.get::<_, bool>(7)?,
        ))
    })?;
    let (mut out, mut already) = (Vec::new(), 0);
    for row in rows {
        let (c, converted) = row?;
        if !formats.contains(&c.format) || ids.is_some_and(|ids| !ids.contains(&c.id)) {
            continue;
        }
        if converted {
            already += 1;
        } else {
            out.push(c);
        }
    }
    Ok((out, already))
}

/// Estimativa do tamanho do MP3 320 desta faixa.
#[must_use]
pub fn estimated_mp3_bytes(c: &Candidate) -> i64 {
    c.duration_ms.unwrap_or(0) * MP3_320_BYTES_PER_MS
}

/// Um MP3 criado, pronto para entrar na biblioteca.
#[derive(Debug, Clone)]
pub struct Created {
    /// A faixa de onde o áudio foi convertido (`derived_from`).
    pub original: TrackId,
    /// De quem copiar os metadados (normalmente `original`; nas duplicatas, quem tem mais).
    pub meta_from: TrackId,
    /// Outras faixas, em ordem, que preenchem o que `meta_from` não tem (só campos vazios).
    pub fill_from: Vec<TrackId>,
    pub source_id: i64,
    pub scanned: ScannedTrack,
    pub path: PathBuf,
}

/// Completa os campos vazios da faixa `id` com os de `other` (o que já tem valor não muda).
fn fill_empty(tx: &rusqlite::Transaction<'_>, id: i64, other: TrackId) -> Result<()> {
    tx.execute(
        "UPDATE track SET
            title = coalesce(track.title, o.title), artist = coalesce(track.artist, o.artist),
            album = coalesce(track.album, o.album), version = coalesce(track.version, o.version),
            label = coalesce(track.label, o.label), year = coalesce(track.year, o.year),
            comment = coalesce(track.comment, o.comment),
            genre_state = CASE WHEN track.genre_id IS NULL AND o.genre_id IS NOT NULL
                               THEN o.genre_state ELSE track.genre_state END,
            genre_id = coalesce(track.genre_id, o.genre_id),
            rating = CASE WHEN track.rating = 0 THEN o.rating ELSE track.rating END,
            bpm = coalesce(track.bpm, o.bpm), musical_key = coalesce(track.musical_key, o.musical_key),
            energy = coalesce(track.energy, o.energy), lufs = coalesce(track.lufs, o.lufs),
            artwork_id = coalesce(track.artwork_id, o.artwork_id)
         FROM (SELECT * FROM track WHERE id = ?2) AS o
         WHERE track.id = ?1",
        params![id, other.0],
    )?;
    Ok(())
}

/// Registra os MP3 criados: faixas novas (`derived_from` + metadados copiados da original) e
/// uma ação `file_op` com um arquivo por faixa. Devolve a ação e os ids das faixas novas.
pub fn record_created(
    conn: &mut Connection,
    items: &[Created],
    origin: &Origin,
    now: i64,
) -> Result<Option<(ActionId, Vec<TrackId>)>> {
    if items.is_empty() {
        return Ok(None);
    }
    let tx = conn.transaction()?;
    let mut new_ids = Vec::with_capacity(items.len());
    let mut changes = Vec::with_capacity(items.len());
    for it in items {
        upsert_scanned(&tx, it.source_id, std::slice::from_ref(&it.scanned), now)?;
        let id: i64 = tx.query_row(
            "SELECT id FROM track WHERE source_id = ?1 AND rel_path = ?2",
            params![it.source_id, it.scanned.rel_path],
            |r| r.get(0),
        )?;
        // Os metadados do banco são a fonte da verdade (o ID3 guarda o BPM só como inteiro).
        tx.execute(
            "UPDATE track SET derived_from = ?2, dirty = 0, status = 'ok',
                title = o.title, artist = o.artist, album = o.album, version = o.version,
                label = o.label, year = o.year, comment = o.comment, genre_id = o.genre_id,
                genre_state = o.genre_state, rating = o.rating, bpm = o.bpm, musical_key = o.musical_key,
                energy = o.energy, lufs = o.lufs, artwork_id = o.artwork_id
             FROM (SELECT * FROM track WHERE id = ?3) AS o
             WHERE track.id = ?1",
            params![id, it.original.0, it.meta_from.0],
        )?;
        for other in &it.fill_from {
            fill_empty(&tx, id, *other)?;
        }
        new_ids.push(TrackId(id));
        changes.push(Change {
            entity: Entity::Track,
            entity_id: id,
            field: "status".into(),
            old_value: None,
            new_value: Some("ok".into()),
        });
    }
    let args = format!(r#"{{"count":{}}}"#, items.len());
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::FileOp,
            origin,
            description_key: "history-convert",
            description_args_json: Some(&args),
            screen: Some("conversion"),
            at_unix: now,
        },
        &changes,
    )?;
    {
        let mut ins = tx.prepare(
            "INSERT INTO file_op (action_id, op, dst_path, state, at) VALUES (?1, 'create', ?2, 'done', ?3)",
        )?;
        for it in items {
            ins.execute(params![action.0, it.path.to_string_lossy(), now])?;
        }
    }
    tx.commit()?;
    Ok(Some((action, new_ids)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        duplicates::{action_files, next_file_action, set_files_state},
        edit::{Edit, Field, apply},
        library::{ensure_source, upsert_scanned},
    };

    fn seed() -> (Connection, i64) {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |n: &str, fmt: &str| ScannedTrack {
            rel_path: n.into(),
            quick_hash: n.into(),
            format: fmt.into(),
            duration_ms: Some(10_000),
            file_size: 1_000_000,
            ..Default::default()
        };
        upsert_scanned(
            &tx,
            src,
            &[mk("a.wav", "wav"), mk("b.flac", "flac"), mk("c.mp3", "mp3")],
            0,
        )
        .unwrap();
        tx.commit().unwrap();
        (conn, src)
    }

    #[test]
    fn candidates_by_format_and_estimate() {
        let (conn, _) = seed();
        let (c, already) = candidates(&conn, &["wav".into()], None).unwrap();
        assert_eq!((c.len(), already), (1, 0));
        assert_eq!(estimated_mp3_bytes(&c[0]), 400_000);
        let (c, _) = candidates(&conn, &["wav".into(), "flac".into()], None).unwrap();
        assert_eq!(c.len(), 2);
        let (c, _) = candidates(&conn, &["wav".into()], Some(&[TrackId(2)])).unwrap();
        assert_eq!(c, vec![]);
    }

    #[test]
    fn recording_links_copies_metadata_and_undoes_as_one_action() {
        let (mut conn, src) = seed();
        apply(
            &mut conn,
            &[TrackId(1)],
            &[
                Edit {
                    field: Field::Genre,
                    value: Some("House".into()),
                },
                Edit {
                    field: Field::Rating,
                    value: Some("4".into()),
                },
                Edit {
                    field: Field::Bpm,
                    value: Some("125.5".into()),
                },
            ],
            &Origin::User,
            None,
            3,
        )
        .unwrap();
        let (cands, _) = candidates(&conn, &["wav".into()], None).unwrap();
        let created = Created {
            original: cands[0].id,
            meta_from: cands[0].id,
            fill_from: Vec::new(),
            source_id: src,
            scanned: ScannedTrack {
                rel_path: "a.mp3".into(),
                quick_hash: "mp3".into(),
                format: "mp3".into(),
                bitrate: Some(320),
                ..Default::default()
            },
            path: PathBuf::from("/m/a.mp3"),
        };
        let (action, ids) = record_created(&mut conn, &[created], &Origin::User, 10)
            .unwrap()
            .unwrap();

        let (genre, rating, bpm, from, dirty): (i64, u8, f64, i64, bool) = conn
            .query_row(
                "SELECT genre_id, rating, bpm, derived_from, dirty FROM track WHERE id = ?1",
                [ids[0].0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!((rating, from, dirty), (4, 1, false));
        assert!(
            (bpm - 125.5).abs() < 1e-9 && genre > 0,
            "metadados do banco, inclusive BPM decimal"
        );

        // Já convertida: não aparece mais como candidata.
        let (c, already) = candidates(&conn, &["wav".into()], None).unwrap();
        assert_eq!((c.len(), already), (0, 1));

        let files = action_files(&conn, action).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            (files[0].op.as_str(), files[0].track),
            ("create", Some(ids[0]))
        );
        assert_eq!(files[0].path, PathBuf::from("/m/a.mp3"));
        assert_eq!(next_file_action(&conn, false).unwrap(), Some(action));

        // Desfazer: o MP3 sai da biblioteca e a original volta a ser candidata.
        set_files_state(&mut conn, action, true, false, 11).unwrap();
        let (c, already) = candidates(&conn, &["wav".into()], None).unwrap();
        assert_eq!((c.len(), already), (1, 0));
        set_files_state(&mut conn, action, false, true, 12).unwrap();
        assert_eq!(candidates(&conn, &["wav".into()], None).unwrap().1, 1);
    }
}
