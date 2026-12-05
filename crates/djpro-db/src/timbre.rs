//! Vetores de timbre da similaridade básica (spec §7.6), na tabela `track_embedding`.
//!
//! O cálculo fica em `djpro-analysis` e acontece no mesmo passe da assinatura: uma faixa está
//! pendente se falta a assinatura (ver [`crate::signature::pending`]) ou o vetor da versão atual.
//! Faixas em que o timbre não deu para calcular ficam com o vetor vazio, para não serem tentadas
//! de novo.

use djpro_core::ids::TrackId;
use rusqlite::{Connection, params};

use crate::{Result, genre_state::GenreState};

/// Identificador do "modelo" de timbre na tabela de embeddings.
pub const MODEL: &str = "timbre";

/// Guarda o vetor (`None` = não deu para calcular; marca como tentada).
pub fn save(conn: &Connection, id: TrackId, version: &str, vector: Option<&[u8]>) -> Result<()> {
    conn.execute(
        "INSERT INTO track_embedding (track_id, model_id, model_version, vector)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (track_id, model_id) DO UPDATE SET model_version = excluded.model_version,
            vector = excluded.vector",
        params![id.0, MODEL, version, vector.unwrap_or_default()],
    )?;
    Ok(())
}

/// Uma faixa que pode aparecer nas "Parecidas".
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub id: TrackId,
    /// Bytes do vetor (`f32` little-endian); vazio = sem timbre.
    pub vector: Vec<u8>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    /// Gênero atual (nome), para a sugestão de gênero aprender com as já classificadas.
    pub genre: Option<String>,
    /// Quem sustenta o gênero: só o confirmado pelo DJ ensina o módulo (spec §11.2).
    pub genre_state: GenreState,
}

/// Todas as faixas disponíveis com o vetor de timbre da versão atual (as sem vetor vêm vazias,
/// para a referência poder ser qualquer faixa).
pub fn candidates(conn: &Connection, version: &str) -> Result<Vec<Candidate>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, e.vector, t.bpm, t.musical_key, g.name, t.genre_state
         FROM track t
         LEFT JOIN genre g ON g.id = t.genre_id
         LEFT JOIN track_embedding e
           ON e.track_id = t.id AND e.model_id = ?1 AND e.model_version = ?2
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map(params![MODEL, version], |r| {
        Ok(Candidate {
            id: TrackId(r.get(0)?),
            vector: r.get::<_, Option<Vec<u8>>>(1)?.unwrap_or_default(),
            bpm: r.get(2)?,
            key: r.get(3)?,
            genre: r.get(4)?,
            genre_state: GenreState::parse(&r.get::<_, String>(5)?).unwrap_or(GenreState::File),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Bytes do vetor de timbre da faixa na versão atual (`None` se ainda não calculado ou se não
/// deu para calcular).
pub fn vector_of(conn: &Connection, id: TrackId, version: &str) -> Result<Option<Vec<u8>>> {
    use rusqlite::OptionalExtension;
    let v: Option<Vec<u8>> = conn
        .query_row(
            "SELECT vector FROM track_embedding
             WHERE track_id = ?1 AND model_id = ?2 AND model_version = ?3",
            params![id.0, MODEL, version],
            |r| r.get(0),
        )
        .optional()?;
    Ok(v.filter(|v| !v.is_empty()))
}

/// Dentre `ids`, as faixas que ainda não tentaram o timbre da versão atual (nem as que falharam,
/// que ficam com vetor vazio), com o caminho do arquivo. Mantém a ordem pedida.
pub fn missing(
    conn: &Connection,
    ids: &[TrackId],
    version: &str,
) -> Result<Vec<(TrackId, std::path::PathBuf)>> {
    let mut stmt = conn.prepare(
        "SELECT s.root_path, t.rel_path
         FROM track t JOIN source s ON s.id = t.source_id
         WHERE t.id = ?1 AND t.status = 'ok' AND s.excluded = 0
           AND NOT EXISTS (SELECT 1 FROM track_embedding e
                           WHERE e.track_id = t.id AND e.model_id = ?2 AND e.model_version = ?3)",
    )?;
    let mut out = Vec::new();
    for &id in ids {
        let found: Option<(String, String)> = {
            use rusqlite::OptionalExtension;
            stmt.query_row(params![id.0, MODEL, version], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
        };
        if let Some((root, rel)) = found {
            out.push((id, std::path::Path::new(&root).join(rel)));
        }
    }
    Ok(out)
}

/// Quantas faixas têm vetor de timbre / quantas existem.
pub fn coverage(conn: &Connection, version: &str) -> Result<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT coalesce(sum(length(e.vector) > 0), 0), count(*)
         FROM track t
         LEFT JOIN track_embedding e
           ON e.track_id = t.id AND e.model_id = ?1 AND e.model_version = ?2
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)",
        params![MODEL, version],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::library::{ScannedTrack, ensure_source, upsert_scanned};

    #[test]
    fn save_list_and_coverage() {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |n: &str| ScannedTrack {
            rel_path: n.into(),
            quick_hash: n.into(),
            format: "wav".into(),
            ..Default::default()
        };
        upsert_scanned(&tx, src, &[mk("a"), mk("b"), mk("c")], 0).unwrap();
        tx.commit().unwrap();
        save(&conn, TrackId(1), "t1", Some(&[1, 2, 3, 4])).unwrap();
        save(&conn, TrackId(2), "t1", None).unwrap();
        save(&conn, TrackId(3), "t0", Some(&[9, 9, 9, 9])).unwrap();
        let c = candidates(&conn, "t1").unwrap();
        assert_eq!(
            c.iter().map(|x| x.vector.len()).collect::<Vec<_>>(),
            [4, 0, 0],
            "vazio = falhou; versão antiga não vale"
        );
        assert_eq!(coverage(&conn, "t1").unwrap(), (1, 3));
        // Falta o timbre só na que nunca tentou esta versão (a que falhou e a feita não voltam).
        let ids = [TrackId(1), TrackId(2), TrackId(3)];
        let todo = missing(&conn, &ids, "t1").unwrap();
        assert_eq!(todo.iter().map(|(id, _)| id.0).collect::<Vec<_>>(), [3]);
        assert!(todo[0].1.ends_with("c"));
        save(&conn, TrackId(3), "t1", Some(&[5, 5, 5, 5])).unwrap();
        assert_eq!(missing(&conn, &ids, "t1").unwrap().len(), 0);
        assert_eq!(coverage(&conn, "t1").unwrap(), (2, 3));
    }
}
