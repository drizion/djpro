//! Repositórios da biblioteca: fontes, faixas, gêneros e estatísticas de saúde (spec §7, §11).

use std::collections::HashMap;

use djpro_core::ids::{GenreId, TrackId};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::Result;

/// Garante uma linha em `source` para a raiz informada e devolve o id.
pub fn ensure_source(conn: &Connection, root: &str, now: i64) -> Result<i64> {
    if let Some(id) = conn
        .query_row("SELECT id FROM source WHERE root_path = ?1", [root], |r| {
            r.get(0)
        })
        .optional()?
    {
        conn.execute(
            "UPDATE source SET last_seen_at = ?1, excluded = 0 WHERE id = ?2",
            params![now, id],
        )?;
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO source (root_path, last_seen_at) VALUES (?1, ?2)",
        params![root, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Tira a pasta do fluxo de trabalho (ou a devolve): as faixas e análises ficam guardadas, mas
/// somem das telas e dos jobs. Voltar a adicionar a pasta também a devolve.
pub fn set_source_excluded(conn: &Connection, root: &str, excluded: bool) -> Result<()> {
    conn.execute(
        "UPDATE source SET excluded = ?1 WHERE root_path = ?2",
        params![excluded, root],
    )?;
    Ok(())
}

/// Assinatura rápida de um arquivo já indexado, para o rescan incremental.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownFile {
    pub id: TrackId,
    pub size: i64,
    pub mtime: i64,
}

/// Arquivos já conhecidos de uma fonte, por caminho relativo.
pub fn known_files(conn: &Connection, source_id: i64) -> Result<HashMap<String, KnownFile>> {
    let mut stmt =
        conn.prepare("SELECT rel_path, id, file_size, mtime FROM track WHERE source_id = ?1")?;
    let rows = stmt.query_map([source_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            KnownFile {
                id: TrackId(r.get(1)?),
                size: r.get::<_, Option<i64>>(2)?.unwrap_or(-1),
                mtime: r.get::<_, Option<i64>>(3)?.unwrap_or(-1),
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Dados de uma faixa vindos do escaneamento.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScannedTrack {
    pub rel_path: String,
    pub quick_hash: String,
    pub file_size: i64,
    pub mtime: i64,
    pub format: String,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub duration_ms: Option<i64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<i32>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub version: Option<String>,
    /// Estrelas (0 = sem nota).
    pub rating: u8,
    /// Falhou ao ler o arquivo (corrompido ou formato inesperado).
    pub corrupt: bool,
}

/// Insere ou atualiza faixas escaneadas.
///
/// Campos técnicos são sempre atualizados. Metadados só são preenchidos quando a faixa é
/// nova: depois disso, o banco (com histórico) é a fonte, e mudanças externas viram
/// "Alteração externa" numa etapa futura (spec §4.4.5).
pub fn upsert_scanned(
    tx: &Transaction<'_>,
    source_id: i64,
    tracks: &[ScannedTrack],
    now: i64,
) -> Result<usize> {
    let mut genre_cache: HashMap<String, GenreId> = HashMap::new();
    let mut insert = tx.prepare_cached(
        "INSERT INTO track (source_id, rel_path, quick_hash, file_size, mtime, format, bitrate,
            sample_rate, bit_depth, channels, duration_ms, title, artist, album, genre_id, comment,
            year, bpm, musical_key, status, created_at, updated_at, version, rating)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
            ?19, ?20, ?21, ?21, ?22, ?23)
         ON CONFLICT (source_id, rel_path) DO UPDATE SET
            quick_hash = excluded.quick_hash, file_size = excluded.file_size,
            mtime = excluded.mtime, format = excluded.format, bitrate = excluded.bitrate,
            sample_rate = excluded.sample_rate, bit_depth = excluded.bit_depth,
            channels = excluded.channels, duration_ms = excluded.duration_ms,
            status = excluded.status, updated_at = excluded.updated_at,
            artwork_checked = 0",
    )?;
    for t in tracks {
        let genre_id = if let Some(name) = &t.genre {
            if let Some(id) = genre_cache.get(name) {
                Some(*id)
            } else {
                let id = genre_get_or_create(tx, name)?;
                genre_cache.insert(name.clone(), id);
                Some(id)
            }
        } else {
            None
        };
        insert.execute(params![
            source_id,
            t.rel_path,
            t.quick_hash,
            t.file_size,
            t.mtime,
            t.format,
            t.bitrate,
            t.sample_rate,
            t.bit_depth,
            t.channels,
            t.duration_ms,
            t.title,
            t.artist,
            t.album,
            genre_id.map(|g| g.0),
            t.comment,
            t.year,
            t.bpm,
            t.key,
            if t.corrupt { "corrupt" } else { "ok" },
            now,
            t.version,
            t.rating,
        ])?;
    }
    Ok(tracks.len())
}

/// Marca como ausentes as faixas cujos ids não foram vistos; reativa as que voltaram.
pub fn mark_missing(tx: &Transaction<'_>, ids: &[TrackId], now: i64) -> Result<usize> {
    let mut stmt = tx.prepare_cached(
        "UPDATE track SET status = 'missing', updated_at = ?2 WHERE id = ?1 AND status != 'missing'",
    )?;
    let mut n = 0;
    // Sumiu de novo depois de voltar: a dispensa anterior não vale mais.
    let mut undismiss = tx.prepare_cached("DELETE FROM missing_dismissed WHERE track_id = ?1")?;
    for id in ids {
        let changed = stmt.execute(params![id.0, now])?;
        if changed > 0 {
            undismiss.execute([id.0])?;
        }
        n += changed;
    }
    Ok(n)
}

/// Busca um gênero por nome ou apelido (sem diferenciar maiúsculas); cria se não existir.
pub fn genre_get_or_create(conn: &Connection, name: &str) -> Result<GenreId> {
    let name = name.trim();
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM genre WHERE name = ?1
             UNION SELECT genre_id FROM genre_alias WHERE alias = ?1 LIMIT 1",
            [name],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = found {
        return Ok(GenreId(id));
    }
    // "Funk; Bruxaria": a tag que o DJPro grava para um estilo (spec §11.2.4) volta ao estilo.
    if let Some(id) = style_from_family_tag(conn, name)? {
        return Ok(id);
    }
    conn.execute("INSERT INTO genre (name) VALUES (?1)", [name])?;
    Ok(GenreId(conn.last_insert_rowid()))
}

/// O estilo que uma tag "Família; estilo" nomeia, se a família e o estilo existem.
fn style_from_family_tag(conn: &Connection, tag: &str) -> Result<Option<GenreId>> {
    let Some((family, style)) = tag.split_once(';') else {
        return Ok(None);
    };
    let (family, style) = (family.trim().to_lowercase(), style.trim().to_lowercase());
    if family.is_empty() || style.is_empty() {
        return Ok(None);
    }
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name FROM genre c JOIN genre p ON p.id = c.parent_id
         WHERE lower(p.name) = ?1",
    )?;
    let children = stmt
        .query_map([&family], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(children.into_iter().find_map(|(id, name)| {
        let name = name.to_lowercase();
        let short = name.strip_prefix(&family).map_or(name.as_str(), |r| {
            r.trim_start_matches(|c: char| c.is_whitespace() || "-–—:/_·".contains(c))
        });
        (name == style || short == style).then_some(GenreId(id))
    }))
}

/// Números da tela "Resultado do escaneamento" e do painel de saúde (spec §6.5, §7.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryStats {
    pub total: i64,
    pub total_bytes: i64,
    pub by_format: Vec<(String, i64)>,
    pub missing_artist: i64,
    pub missing_title: i64,
    pub missing_genre: i64,
    /// Com gênero que o DJ ainda não confirmou (spec §11.2): não ensina o módulo de gênero.
    pub genre_unconfirmed: i64,
    pub missing_bpm: i64,
    pub low_bitrate: i64,
    pub corrupt: i64,
    pub missing_files: i64,
    /// Faixas que compartilham tamanho e hash rápido com outra (candidatas a duplicata).
    pub possible_duplicates: i64,
}

pub fn stats(conn: &Connection) -> Result<LibraryStats> {
    let mut s = conn.query_row(
        "SELECT count(*), coalesce(sum(file_size), 0),
            sum(artist IS NULL), sum(title IS NULL), sum(genre_id IS NULL), sum(bpm IS NULL),
            sum(format = 'mp3' AND bitrate < 256), sum(status = 'corrupt'),
            sum(genre_id IS NOT NULL AND genre_state != 'confirmed')
         FROM track WHERE status != 'missing' AND source_id NOT IN (SELECT id FROM source WHERE excluded = 1)",
        [],
        |r| {
            Ok(LibraryStats {
                total: r.get(0)?,
                total_bytes: r.get(1)?,
                missing_artist: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                missing_title: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                missing_genre: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                missing_bpm: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                low_bitrate: r.get::<_, Option<i64>>(6)?.unwrap_or(0),
                corrupt: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                genre_unconfirmed: r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                ..Default::default()
            })
        },
    )?;
    s.missing_files = conn.query_row(
        "SELECT count(*) FROM track WHERE status = 'missing' AND source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
           AND id NOT IN (SELECT track_id FROM missing_dismissed)",
        [],
        |r| r.get(0),
    )?;
    s.possible_duplicates = conn.query_row(
        "SELECT coalesce(sum(n), 0) FROM (
            SELECT count(*) AS n FROM track
            WHERE status != 'missing' AND quick_hash IS NOT NULL AND source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
            GROUP BY quick_hash, file_size HAVING n > 1)",
        [],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare(
        "SELECT format, count(*) FROM track WHERE status != 'missing' AND source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         GROUP BY format ORDER BY count(*) DESC",
    )?;
    s.by_format = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(s)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn track(rel: &str, format: &str, genre: Option<&str>) -> ScannedTrack {
        ScannedTrack {
            rel_path: rel.into(),
            quick_hash: format!("h-{rel}"),
            file_size: 100,
            mtime: 1,
            format: format.into(),
            genre: genre.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn upsert_stats_and_missing() {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "D:/Musicas", 0).unwrap();
        assert_eq!(ensure_source(&conn, "D:/Musicas", 1).unwrap(), src);

        let tx = conn.transaction().unwrap();
        let batch = [
            track("a.wav", "wav", Some("House")),
            track("b.wav", "wav", Some("house")),
            track("c.mp3", "mp3", None),
        ];
        upsert_scanned(&tx, src, &batch, 10).unwrap();
        tx.commit().unwrap();

        let s = stats(&conn).unwrap();
        assert_eq!(s.total, 3);
        assert_eq!(s.by_format, vec![("wav".into(), 2), ("mp3".into(), 1)]);
        assert_eq!(s.missing_genre, 1);
        let genres: i64 = conn
            .query_row("SELECT count(*) FROM genre", [], |r| r.get(0))
            .unwrap();
        assert_eq!(genres, 1, "House e house são o mesmo gênero");

        let known = known_files(&conn, src).unwrap();
        let tx = conn.transaction().unwrap();
        assert_eq!(mark_missing(&tx, &[known["c.mp3"].id], 20).unwrap(), 1);
        tx.commit().unwrap();
        let s = stats(&conn).unwrap();
        assert_eq!((s.total, s.missing_files), (2, 1));
    }

    #[test]
    fn duplicates_by_quick_hash() {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let mut a = track("x/a.mp3", "mp3", None);
        let mut b = track("y/a.mp3", "mp3", None);
        a.quick_hash = "same".into();
        b.quick_hash = "same".into();
        let tx = conn.transaction().unwrap();
        upsert_scanned(&tx, src, &[a, b, track("z.mp3", "mp3", None)], 0).unwrap();
        tx.commit().unwrap();
        assert_eq!(stats(&conn).unwrap().possible_duplicates, 2);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod family_tag_tests {
    use super::*;

    #[test]
    fn a_family_style_tag_resolves_to_the_existing_style() {
        let mut conn = crate::open_in_memory().unwrap();
        let funk = genre_get_or_create(&conn, "Funk").unwrap();
        let brux = genre_get_or_create(&conn, "Funk Bruxaria").unwrap();
        crate::genres::set_parent(
            &mut conn,
            brux,
            Some(funk),
            &djpro_core::history::Origin::User,
            1,
        )
        .unwrap();
        assert_eq!(genre_get_or_create(&conn, "Funk; Bruxaria").unwrap(), brux);
        assert_eq!(
            genre_get_or_create(&conn, "funk;funk bruxaria").unwrap(),
            brux
        );
        // Sem estilo com esse nome, vira um gênero novo como qualquer outro.
        let other = genre_get_or_create(&conn, "Funk; Outro").unwrap();
        assert_ne!(other, brux);
    }
}
