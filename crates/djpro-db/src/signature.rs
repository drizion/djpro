//! Armazenamento da assinatura da faixa (spec §7.4): `audio_hash` e fingerprint.
//!
//! O cálculo fica em `djpro-analysis`; aqui só se decide **quem** precisa de assinatura e se
//! guarda o resultado. Uma faixa cuja análise falhou (curta demais, ilegível) também é
//! registrada, sem hash, para não ser tentada de novo a cada execução.

use std::path::PathBuf;

use djpro_core::ids::TrackId;
use rusqlite::{Connection, params};

use crate::{Result, duplicates::encode_fp};

/// Faixas sem assinatura na versão atual, com o arquivo modificado depois do cálculo ou sem o
/// vetor de timbre da versão `timbre` (calculado no mesmo passe, spec §7.6).
pub fn pending(conn: &Connection, version: &str, timbre: &str) -> Result<Vec<(TrackId, PathBuf)>> {
    pending_in(conn, version, timbre, None)
}

/// Como [`pending`], mas só das pastas da biblioteca (`source.id`) em `sources`; `None` = todas.
pub fn pending_in(
    conn: &Connection,
    version: &str,
    timbre: &str,
    sources: Option<&[i64]>,
) -> Result<Vec<(TrackId, PathBuf)>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path, t.source_id
         FROM track t
         JOIN source s ON s.id = t.source_id
         LEFT JOIN track_signature g ON g.track_id = t.id
         LEFT JOIN track_embedding e
           ON e.track_id = t.id AND e.model_id = 'timbre' AND e.model_version = ?2
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
           AND (g.track_id IS NULL OR g.module_version != ?1
                OR g.computed_at < coalesce(t.mtime, 0) OR e.track_id IS NULL)
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map([version, timbre], |r| {
        let root: String = r.get(1)?;
        let rel: String = r.get(2)?;
        Ok((
            r.get::<_, i64>(3)?,
            TrackId(r.get(0)?),
            std::path::Path::new(&root).join(rel),
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (source, id, path) = row?;
        if sources.is_none_or(|s| s.contains(&source)) {
            out.push((id, path));
        }
    }
    Ok(out)
}

/// Resultado do cálculo para uma faixa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computed {
    pub audio_hash: String,
    pub fingerprint: Vec<u32>,
    pub duration_ms: i64,
}

/// Guarda a assinatura (`None` = a análise falhou; só marca como tentada).
pub fn save(
    conn: &Connection,
    id: TrackId,
    version: &str,
    result: Option<&Computed>,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO track_signature
            (track_id, module_version, audio_hash, fingerprint, fingerprint_duration_ms, computed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (track_id) DO UPDATE SET module_version = excluded.module_version,
            audio_hash = excluded.audio_hash, fingerprint = excluded.fingerprint,
            fingerprint_duration_ms = excluded.fingerprint_duration_ms,
            computed_at = excluded.computed_at",
        params![
            id.0,
            version,
            result.map(|r| r.audio_hash.as_str()),
            result.map(|r| encode_fp(&r.fingerprint)),
            result.map(|r| r.duration_ms),
            now
        ],
    )?;
    Ok(())
}

/// Quantas faixas já passaram pela análise de áudio (assinatura válida e timbre tentado) /
/// quantas existem (para mostrar o andamento).
pub fn coverage(conn: &Connection, version: &str, timbre: &str) -> Result<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT
            coalesce(sum(g.audio_hash IS NOT NULL AND g.module_version = ?1
                         AND g.computed_at >= coalesce(t.mtime, 0) AND e.track_id IS NOT NULL), 0),
            count(*)
         FROM track t LEFT JOIN track_signature g ON g.track_id = t.id
         LEFT JOIN track_embedding e
           ON e.track_id = t.id AND e.model_id = 'timbre' AND e.model_version = ?2
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)",
        [version, timbre],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::library::{ScannedTrack, ensure_source, upsert_scanned};

    fn seed() -> Connection {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |n: &str| ScannedTrack {
            rel_path: n.into(),
            quick_hash: n.into(),
            mtime: 10,
            format: "wav".into(),
            ..Default::default()
        };
        upsert_scanned(&tx, src, &[mk("a"), mk("b")], 0).unwrap();
        tx.commit().unwrap();
        conn
    }

    #[test]
    fn pending_until_saved_failures_included_and_version_bump_redoes() {
        let conn = seed();
        assert_eq!(pending(&conn, "v1", "t1").unwrap().len(), 2);
        let ok = Computed {
            audio_hash: "h".into(),
            fingerprint: vec![1, 2, 3],
            duration_ms: 5000,
        };
        save(&conn, TrackId(1), "v1", Some(&ok), 20).unwrap();
        save(&conn, TrackId(2), "v1", None, 20).unwrap();
        assert_eq!(
            pending(&conn, "v1", "t1").unwrap().len(),
            2,
            "falta o timbre (mesmo passe)"
        );
        crate::timbre::save(&conn, TrackId(1), "t1", Some(&[0; 4])).unwrap();
        crate::timbre::save(&conn, TrackId(2), "t1", None).unwrap();
        assert_eq!(pending(&conn, "v1", "t1").unwrap(), vec![]);
        assert_eq!(pending(&conn, "v1", "t2").unwrap().len(), 2, "timbre novo");
        assert_eq!(coverage(&conn, "v1", "t1").unwrap(), (1, 2));

        // Algoritmo novo: refaz todas. Arquivo modificado depois do cálculo: refaz só essa.
        assert_eq!(pending(&conn, "v2", "t1").unwrap().len(), 2);
        conn.execute("UPDATE track SET mtime = 99 WHERE id = 1", [])
            .unwrap();
        assert_eq!(pending(&conn, "v1", "t1").unwrap().len(), 1);
    }

    #[test]
    fn pending_can_be_limited_to_some_library_folders() {
        let mut conn = seed();
        let other = ensure_source(&conn, "/n", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let c = ScannedTrack {
            rel_path: "c".into(),
            quick_hash: "c".into(),
            mtime: 10,
            format: "wav".into(),
            ..Default::default()
        };
        upsert_scanned(&tx, other, &[c], 0).unwrap();
        tx.commit().unwrap();

        assert_eq!(pending(&conn, "v1", "t1").unwrap().len(), 3);
        assert_eq!(
            pending_in(&conn, "v1", "t1", Some(&[other])).unwrap().len(),
            1
        );
        assert_eq!(pending_in(&conn, "v1", "t1", Some(&[])).unwrap(), vec![]);
        assert_eq!(pending_in(&conn, "v1", "t1", None).unwrap().len(), 3);
    }

    #[test]
    fn fingerprint_round_trips_through_bytes() {
        let conn = seed();
        let fp = vec![0xDEAD_BEEF, 0, u32::MAX];
        let c = Computed {
            audio_hash: "h".into(),
            fingerprint: fp.clone(),
            duration_ms: 1,
        };
        save(&conn, TrackId(1), "v1", Some(&c), 1).unwrap();
        let blob: Vec<u8> = conn
            .query_row(
                "SELECT fingerprint FROM track_signature WHERE track_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(crate::duplicates::decode_fp(&blob), fp);
    }
}
