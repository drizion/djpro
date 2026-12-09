//! Consultas da biblioteca (spec §10.1): visões da navegação lateral, busca com sintaxe
//! simples, ordenação e paginação para a tabela virtualizada.
//!
//! Sintaxe da busca (tudo opcional, combinável):
//! - palavras soltas → busca textual em título, artista, álbum e comentário (prefixo);
//! - `bpm:124-128` ou `bpm:125` (±0,5);
//! - `genero:house` (nome ou apelido; aceita `genre:`);
//! - `nota>=4`, `nota<=2`, `nota:3` (aceita `rating`);
//! - `formato:wav` (aceita `format:`);
//! - `sem:genero`, `sem:bpm`, `sem:artista`, `sem:titulo`, `sem:nota`, `sem:capa`.

use djpro_core::ids::{GenreId, TrackId};
use rusqlite::{Connection, ToSql, params};

use crate::{Result, genre_state::GenreState};

/// Visões fixas da navegação lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    #[default]
    All,
    NoGenre,
    NoBpm,
    Unreadable,
    Missing,
    /// Alterações ainda não gravadas nos arquivos.
    Dirty,
    /// Marcadas no Garimpo para revisar/remover.
    Review,
    /// Com gênero que o DJ ainda não confirmou (do arquivo, sem revisão ou duvidoso).
    GenreUnconfirmed,
}

/// Colunas ordenáveis. Lista fechada: nunca interpolar nome de coluna vindo da UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SortColumn {
    #[default]
    Artist,
    Title,
    Genre,
    Bpm,
    Key,
    Energy,
    Rating,
    Duration,
    Format,
    Added,
    /// Ordem da playlist aberta (`TrackQuery::playlist`); sem playlist, vale como `Artist`.
    Position,
}

impl SortColumn {
    fn sql(self) -> &'static str {
        match self {
            Self::Artist | Self::Position => "t.artist COLLATE NOCASE",
            Self::Title => "t.title COLLATE NOCASE",
            Self::Genre => "g.name COLLATE NOCASE",
            Self::Bpm => "t.bpm",
            Self::Key => "t.musical_key",
            Self::Energy => "t.energy",
            Self::Rating => "t.rating",
            Self::Duration => "t.duration_ms",
            Self::Format => "t.format",
            Self::Added => "t.created_at",
        }
    }
}

/// Pasta escolhida na navegação: todas as faixas dela, subpastas incluídas.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct FolderFilter {
    pub source: i64,
    /// Caminho relativo à fonte, com `/`; vazio = a fonte inteira.
    pub path: String,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct TrackQuery {
    pub view: View,
    pub genre: Option<GenreId>,
    pub folder: Option<FolderFilter>,
    /// Só as faixas desta playlist manual.
    pub playlist: Option<i64>,
    /// Qualquer um destes gêneros (subgêneros incluídos). Soma-se ao `genre`, se houver.
    pub genres: Vec<GenreId>,
    /// Qualquer um destes artistas (nome exato, sem diferenciar maiúsculas).
    pub artists: Vec<String>,
    /// Qualquer uma destas notas (0 = sem nota).
    pub ratings: Vec<u8>,
    /// BPM dentro de qualquer uma destas faixas (mín, máx), extremos incluídos.
    pub bpm_ranges: Vec<(f64, f64)>,
    /// Qualquer um destes tons (notação gravada na faixa, ex.: `8A`, sem diferenciar maiúsculas).
    pub keys: Vec<String>,
    /// Energia entre (mín, máx), 1–10, extremos incluídos.
    pub energy: Option<(u8, u8)>,
    pub search: String,
    pub sort: SortColumn,
    pub descending: bool,
    pub offset: u32,
    pub limit: u32,
}

/// Linha da tabela da biblioteca.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TrackRow {
    pub id: TrackId,
    pub rel_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub version: Option<String>,
    pub genre_id: Option<GenreId>,
    pub genre: Option<String>,
    pub genre_color: Option<String>,
    /// Quem sustenta o gênero: confirmado pelo DJ, do arquivo, sem revisão ou duvidoso (§11.2).
    pub genre_state: GenreState,
    pub rating: u8,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub year: Option<i32>,
    pub comment: Option<String>,
    pub duration_ms: Option<i64>,
    pub format: String,
    pub bitrate: Option<u32>,
    pub status: String,
    pub dirty: bool,
    /// Marcada para revisar/remover (Garimpo).
    pub review: bool,
    /// Hash da capa (arquivos em `<cache>/artwork/`, ver `crate::artwork`).
    pub artwork: Option<String>,
    /// Energia 1–10.
    pub energy: Option<u8>,
    /// Loudness integrado (LUFS).
    pub lufs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TrackPage {
    pub rows: Vec<TrackRow>,
    /// Total de faixas que atendem ao filtro (para o tamanho da rolagem).
    pub total: i64,
}

const SELECT: &str = "SELECT t.id, t.rel_path, t.title, t.artist, t.album, t.version, t.genre_id,
        g.name, g.color, t.rating, t.bpm, t.musical_key, t.year, t.comment, t.duration_ms,
        t.format, t.bitrate, t.status, t.dirty, t.review, a.hash, t.energy, t.lufs, t.genre_state
     FROM track t LEFT JOIN genre g ON g.id = t.genre_id
     LEFT JOIN artwork a ON a.id = t.artwork_id";

fn map_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TrackRow> {
    Ok(TrackRow {
        id: TrackId(r.get(0)?),
        rel_path: r.get(1)?,
        title: r.get(2)?,
        artist: r.get(3)?,
        album: r.get(4)?,
        version: r.get(5)?,
        genre_id: r.get::<_, Option<i64>>(6)?.map(GenreId),
        genre: r.get(7)?,
        genre_color: r.get(8)?,
        genre_state: r
            .get::<_, String>(23)
            .ok()
            .and_then(|s| GenreState::parse(&s))
            .unwrap_or(GenreState::File),
        rating: r.get(9)?,
        bpm: r.get(10)?,
        key: r.get(11)?,
        year: r.get(12)?,
        comment: r.get(13)?,
        duration_ms: r.get(14)?,
        format: r.get(15)?,
        bitrate: r.get(16)?,
        status: r.get(17)?,
        dirty: r.get(18)?,
        review: r.get(19)?,
        artwork: r.get(20)?,
        energy: r.get(21)?,
        lufs: r.get(22)?,
    })
}

/// Condição de pasta: a fonte e, se houver caminho, o prefixo `caminho/` (subpastas incluídas).
fn folder_condition(f: &FolderFilter, conds: &mut Vec<String>, params: &mut Vec<Box<dyn ToSql>>) {
    params.push(Box::new(f.source));
    conds.push(format!("t.source_id = ?{}", params.len()));
    if !f.path.is_empty() {
        let prefix = format!("{}/", f.path.trim_matches('/'));
        params.push(Box::new(
            i64::try_from(prefix.chars().count()).unwrap_or(i64::MAX),
        ));
        params.push(Box::new(prefix));
        conds.push(format!(
            "substr(t.rel_path, 1, ?{}) = ?{}",
            params.len() - 1,
            params.len()
        ));
    }
}

/// Filtros avançados do Garimpo: vários gêneros, artistas e faixas de BPM. Dentro de cada grupo
/// vale "ou"; entre grupos, "e".
fn refine_conditions(q: &TrackQuery, conds: &mut Vec<String>, params: &mut Vec<Box<dyn ToSql>>) {
    if !q.genres.is_empty() {
        let first = params.len() + 1;
        let marks: Vec<String> = (0..q.genres.len())
            .map(|i| format!("?{}", first + i))
            .collect();
        for g in &q.genres {
            params.push(Box::new(g.0));
        }
        let list = marks.join(",");
        conds.push(format!(
            "(t.genre_id IN ({list}) OR t.genre_id IN (SELECT id FROM genre WHERE parent_id IN ({list})))"
        ));
    }
    if !q.artists.is_empty() {
        let first = params.len() + 1;
        let marks: Vec<String> = (0..q.artists.len())
            .map(|i| format!("?{}", first + i))
            .collect();
        for a in &q.artists {
            params.push(Box::new(a.clone()));
        }
        conds.push(format!("t.artist COLLATE NOCASE IN ({})", marks.join(",")));
    }
    if !q.ratings.is_empty() {
        let first = params.len() + 1;
        let marks: Vec<String> = (0..q.ratings.len())
            .map(|i| format!("?{}", first + i))
            .collect();
        for r in &q.ratings {
            params.push(Box::new(i64::from(*r)));
        }
        conds.push(format!("t.rating IN ({})", marks.join(",")));
    }
    if !q.bpm_ranges.is_empty() {
        let mut parts = Vec::new();
        for (a, b) in &q.bpm_ranges {
            params.push(Box::new(a.min(*b)));
            params.push(Box::new(a.max(*b)));
            parts.push(format!(
                "t.bpm BETWEEN ?{} AND ?{}",
                params.len() - 1,
                params.len()
            ));
        }
        conds.push(format!("({})", parts.join(" OR ")));
    }
    if !q.keys.is_empty() {
        let first = params.len() + 1;
        let marks: Vec<String> = (0..q.keys.len())
            .map(|i| format!("?{}", first + i))
            .collect();
        for k in &q.keys {
            params.push(Box::new(k.clone()));
        }
        conds.push(format!(
            "t.musical_key COLLATE NOCASE IN ({})",
            marks.join(",")
        ));
    }
    if let Some((a, b)) = q.energy {
        params.push(Box::new(i64::from(a.min(b))));
        params.push(Box::new(i64::from(a.max(b))));
        conds.push(format!(
            "t.energy BETWEEN ?{} AND ?{}",
            params.len() - 1,
            params.len()
        ));
    }
}

/// Monta o WHERE a partir da visão, do gênero e da busca.
fn playlist_condition(
    playlist: Option<i64>,
    conds: &mut Vec<String>,
    params: &mut Vec<Box<dyn ToSql>>,
) {
    if let Some(p) = playlist {
        params.push(Box::new(p));
        conds.push(format!(
            "t.id IN (SELECT track_id FROM playlist_track WHERE playlist_id = ?{})",
            params.len()
        ));
    }
}

fn where_clause(q: &TrackQuery) -> (String, Vec<Box<dyn ToSql>>) {
    let mut conds: Vec<String> =
        vec!["t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)".into()];
    let mut params: Vec<Box<dyn ToSql>> = Vec::new();

    conds.push(match q.view {
        View::Missing => {
            "t.status = 'missing' AND t.id NOT IN (SELECT track_id FROM missing_dismissed)".into()
        }
        View::Unreadable => "t.status = 'corrupt'".into(),
        _ => "t.status != 'missing'".into(),
    });
    match q.view {
        View::NoGenre => conds.push("t.genre_id IS NULL".into()),
        View::NoBpm => conds.push("t.bpm IS NULL".into()),
        View::Dirty => conds.push("t.dirty = 1".into()),
        View::Review => conds.push("t.review = 1".into()),
        View::GenreUnconfirmed => {
            conds.push("t.genre_id IS NOT NULL AND t.genre_state != 'confirmed'".into());
        }
        _ => {}
    }
    if let Some(g) = q.genre {
        params.push(Box::new(g.0));
        conds.push(format!(
            "(t.genre_id = ?{0} OR t.genre_id IN (SELECT id FROM genre WHERE parent_id = ?{0}))",
            params.len()
        ));
    }

    if let Some(f) = &q.folder {
        folder_condition(f, &mut conds, &mut params);
    }
    playlist_condition(q.playlist, &mut conds, &mut params);
    refine_conditions(q, &mut conds, &mut params);

    let mut words: Vec<String> = Vec::new();
    for token in q.search.split_whitespace() {
        let lower = token.to_lowercase();
        if let Some(v) = strip_any(&lower, &["bpm:"]) {
            let (a, b) = if let Some((a, b)) = v.split_once('-') {
                (a.parse::<f64>().ok(), b.parse::<f64>().ok())
            } else {
                let x = v.parse::<f64>().ok();
                (x.map(|x| x - 0.5), x.map(|x| x + 0.5))
            };
            if let (Some(a), Some(b)) = (a, b) {
                params.push(Box::new(a.min(b)));
                params.push(Box::new(a.max(b)));
                conds.push(format!(
                    "t.bpm BETWEEN ?{} AND ?{}",
                    params.len() - 1,
                    params.len()
                ));
                continue;
            }
        } else if let Some(v) = strip_any(&lower, &["genero:", "gênero:", "genre:"]) {
            params.push(Box::new(v.replace('_', " ")));
            let n = params.len();
            conds.push(format!(
                "t.genre_id IN (SELECT id FROM genre WHERE name = ?{n} COLLATE NOCASE
                  UNION SELECT genre_id FROM genre_alias WHERE alias = ?{n} COLLATE NOCASE)"
            ));
            continue;
        } else if let Some((op, v)) = rating_filter(&lower) {
            params.push(Box::new(v));
            conds.push(format!("t.rating {op} ?{}", params.len()));
            continue;
        } else if let Some(v) = strip_any(&lower, &["formato:", "format:"]) {
            params.push(Box::new(v.to_owned()));
            conds.push(format!("t.format = ?{}", params.len()));
            continue;
        } else if let Some(v) = strip_any(&lower, &["sem:", "without:"]) {
            let c = match v {
                "genero" | "gênero" | "genre" => Some("t.genre_id IS NULL"),
                "bpm" => Some("t.bpm IS NULL"),
                "artista" | "artist" => Some("t.artist IS NULL"),
                "titulo" | "título" | "title" => Some("t.title IS NULL"),
                "nota" | "rating" => Some("t.rating = 0"),
                "capa" | "artwork" | "cover" => Some("t.artwork_id IS NULL"),
                _ => None,
            };
            if let Some(c) = c {
                conds.push(c.into());
                continue;
            }
        }
        words.push(token.to_owned());
    }
    if !words.is_empty() {
        // Cada palavra vira um termo de prefixo entre aspas (escapa a sintaxe do FTS5).
        let fts = words
            .iter()
            .map(|w| format!("\"{}\"*", w.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" ");
        params.push(Box::new(fts));
        conds.push(format!(
            "t.id IN (SELECT rowid FROM track_fts WHERE track_fts MATCH ?{})",
            params.len()
        ));
    }
    (format!(" WHERE {}", conds.join(" AND ")), params)
}

fn strip_any<'a>(s: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes
        .iter()
        .find_map(|p| s.strip_prefix(p))
        .filter(|v| !v.is_empty())
}

fn rating_filter(s: &str) -> Option<(&'static str, u8)> {
    let rest = strip_any(s, &["nota", "rating"])?;
    let (op, v) = if let Some(v) = rest.strip_prefix(">=") {
        (">=", v)
    } else if let Some(v) = rest.strip_prefix("<=") {
        ("<=", v)
    } else {
        (
            "=",
            rest.strip_prefix(':').or_else(|| rest.strip_prefix('='))?,
        )
    };
    v.parse::<u8>().ok().filter(|n| *n <= 5).map(|n| (op, n))
}

/// Página de faixas para a tabela.
pub fn list_tracks(conn: &Connection, q: &TrackQuery) -> Result<TrackPage> {
    let (where_sql, params) = where_clause(q);
    let refs: Vec<&dyn ToSql> = params.iter().map(AsRef::as_ref).collect();

    let total: i64 = conn.query_row(
        &format!("SELECT count(*) FROM track t{where_sql}"),
        refs.as_slice(),
        |r| r.get(0),
    )?;

    let dir = if q.descending { "DESC" } else { "ASC" };
    // Na ordem da playlist, a posição manda (o id é um inteiro, seguro para interpolar).
    let col = match (q.sort, q.playlist) {
        (SortColumn::Position, Some(p)) => format!(
            "(SELECT position FROM playlist_track WHERE playlist_id = {p} AND track_id = t.id)"
        ),
        (sort, _) => sort.sql().to_owned(),
    };
    // Vazios sempre no fim, independente da direção.
    let sql = format!(
        "{SELECT}{where_sql} ORDER BY {col} IS NULL, {col} {dir}, t.title COLLATE NOCASE, t.id
         LIMIT {limit} OFFSET {offset}",
        limit = if q.limit == 0 { 200 } else { q.limit.min(2000) },
        offset = q.offset,
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(refs.as_slice(), map_row)?
        .collect::<Result<_, _>>()?;
    Ok(TrackPage { rows, total })
}

/// Quantas faixas atendem ao filtro (listas inteligentes).
pub fn count_tracks(conn: &Connection, q: &TrackQuery) -> Result<i64> {
    let (where_sql, params) = where_clause(q);
    let refs: Vec<&dyn ToSql> = params.iter().map(AsRef::as_ref).collect();
    Ok(conn.query_row(
        &format!("SELECT count(*) FROM track t{where_sql}"),
        refs.as_slice(),
        |r| r.get(0),
    )?)
}

/// Faixas por id (para atualizar linhas na tela após uma edição).
pub fn tracks_by_ids(conn: &Connection, ids: &[TrackId]) -> Result<Vec<TrackRow>> {
    let mut stmt = conn.prepare_cached(&format!("{SELECT} WHERE t.id = ?1"))?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(row) = stmt.query_map([id.0], map_row)?.next() {
            out.push(row?);
        }
    }
    Ok(out)
}

/// Pasta (qualquer profundidade) com o total de faixas dentro dela, subpastas incluídas.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FolderCount {
    /// Caminho relativo à fonte, com `/`.
    pub path: String,
    pub tracks: i64,
}

/// Fonte (pasta raiz adicionada) com a árvore de pastas que têm faixas.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SourceFolders {
    pub id: i64,
    pub root_path: String,
    pub tracks: i64,
    /// Ordenadas por caminho, então cada pasta vem logo antes das suas subpastas.
    pub folders: Vec<FolderCount>,
}

/// Árvore de pastas por fonte, para a navegação lateral. Não conta faixas ausentes.
pub fn folder_tree(conn: &Connection) -> Result<Vec<SourceFolders>> {
    let mut out: Vec<SourceFolders> = Vec::new();
    let mut src =
        conn.prepare("SELECT id, root_path FROM source WHERE excluded = 0 ORDER BY id")?;
    let sources = src.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut paths =
        conn.prepare("SELECT rel_path FROM track WHERE source_id = ?1 AND status != 'missing'")?;
    for s in sources {
        let (id, root_path) = s?;
        let mut counts: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
        let mut tracks = 0;
        for rel in paths.query_map([id], |r| r.get::<_, String>(0))? {
            tracks += 1;
            let rel = rel?;
            // Cada diretório ancestral do arquivo recebe a faixa.
            let mut end = 0;
            while let Some(i) = rel[end..].find('/') {
                end += i;
                *counts.entry(rel[..end].to_owned()).or_default() += 1;
                end += 1;
            }
        }
        out.push(SourceFolders {
            id,
            root_path,
            tracks,
            folders: counts
                .into_iter()
                .map(|(path, tracks)| FolderCount { path, tracks })
                .collect(),
        });
    }
    Ok(out)
}

/// Artista com o total de faixas, para o filtro do Garimpo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ArtistCount {
    pub name: String,
    pub tracks: i64,
}

/// Artistas da biblioteca (os mais frequentes primeiro). `search` filtra por trecho do nome.
///
/// # Errors
/// Falha de banco.
pub fn artists(conn: &Connection, search: &str, limit: u32) -> Result<Vec<ArtistCount>> {
    let pattern = format!(
        "%{}%",
        search
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let mut stmt = conn.prepare(
        "SELECT artist, count(*) AS n FROM track t
         WHERE artist IS NOT NULL AND artist != '' AND artist LIKE ?1 ESCAPE '\\'
           AND t.status != 'missing'
           AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         GROUP BY artist COLLATE NOCASE
         ORDER BY n DESC, artist COLLATE NOCASE
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![pattern, limit.min(500)], |r| {
        Ok(ArtistCount {
            name: r.get(0)?,
            tracks: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// BPM (arredondado) com o total de faixas, para sugerir os "BPMs favoritos".
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BpmCount {
    pub bpm: i64,
    pub tracks: i64,
}

/// BPMs mais comuns da biblioteca (os mais frequentes primeiro).
///
/// # Errors
/// Falha de banco.
pub fn common_bpms(conn: &Connection, limit: u32) -> Result<Vec<BpmCount>> {
    let mut stmt = conn.prepare(
        "SELECT CAST(round(bpm) AS INTEGER) AS b, count(*) AS n FROM track t
         WHERE bpm IS NOT NULL AND t.status != 'missing'
           AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         GROUP BY b ORDER BY n DESC, b LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit.min(50)], |r| {
        Ok(BpmCount {
            bpm: r.get(0)?,
            tracks: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Gênero com contagem de faixas, para a navegação lateral e o gerenciador (spec §11).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GenreCount {
    pub id: GenreId,
    pub name: String,
    pub parent: Option<GenreId>,
    pub color: String,
    pub favorite: bool,
    pub sort_order: i64,
    pub tracks: i64,
    /// Outros nomes que levam a este gênero ("Tech-House", "tech house"...).
    pub aliases: Vec<String>,
}

pub fn genres_with_counts(conn: &Connection) -> Result<Vec<GenreCount>> {
    let mut stmt = conn.prepare(
        "SELECT g.id, g.name, g.parent_id, g.color, g.favorite, g.sort_order,
            (SELECT count(*) FROM track t WHERE t.genre_id = g.id AND t.status != 'missing'
                 AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1))
         FROM genre g
         ORDER BY g.favorite DESC, g.sort_order, g.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(GenreCount {
            id: GenreId(r.get(0)?),
            name: r.get(1)?,
            parent: r.get::<_, Option<i64>>(2)?.map(GenreId),
            color: r.get(3)?,
            favorite: r.get(4)?,
            sort_order: r.get(5)?,
            tracks: r.get(6)?,
            aliases: Vec::new(),
        })
    })?;
    let mut genres: Vec<GenreCount> = rows.collect::<Result<_, _>>()?;
    let mut alias_stmt =
        conn.prepare("SELECT genre_id, alias FROM genre_alias ORDER BY alias COLLATE NOCASE")?;
    let aliases =
        alias_stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for a in aliases {
        let (gid, alias) = a?;
        if let Some(g) = genres.iter_mut().find(|g| g.id.0 == gid) {
            g.aliases.push(alias);
        }
    }
    Ok(genres)
}

/// Onde está o arquivo de uma faixa e o que identifica a versão dele (para chaves de cache).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackFile {
    pub path: std::path::PathBuf,
    pub file_size: Option<i64>,
    pub mtime: Option<i64>,
}

/// Localiza o arquivo da faixa (raiz da fonte + caminho relativo). `None` se a faixa não
/// existir ou não tiver fonte.
pub fn track_file(conn: &Connection, id: TrackId) -> Result<Option<TrackFile>> {
    let mut stmt = conn.prepare(
        "SELECT s.root_path, t.rel_path, t.file_size, t.mtime
         FROM track t JOIN source s ON s.id = t.source_id WHERE t.id = ?1",
    )?;
    let mut rows = stmt.query_map([id.0], |r| {
        let root: String = r.get(0)?;
        let rel: String = r.get(1)?;
        Ok(TrackFile {
            path: std::path::Path::new(&root).join(rel),
            file_size: r.get(2)?,
            mtime: r.get(3)?,
        })
    })?;
    Ok(rows.next().transpose()?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::library::{ScannedTrack, ensure_source, upsert_scanned};

    fn seed() -> Connection {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let t = |rel: &str, title: &str, artist: &str, genre: Option<&str>, bpm: Option<f64>| {
            ScannedTrack {
                rel_path: rel.into(),
                quick_hash: rel.into(),
                format: rel.rsplit_once('.').map_or("mp3", |(_, e)| e).into(),
                title: Some(title.into()),
                artist: Some(artist.into()),
                genre: genre.map(Into::into),
                bpm,
                ..Default::default()
            }
        };
        let tx = conn.transaction().unwrap();
        upsert_scanned(
            &tx,
            src,
            &[
                t(
                    "a.wav",
                    "Losing It",
                    "Fisher",
                    Some("Tech House"),
                    Some(125.0),
                ),
                t(
                    "b.mp3",
                    "Jealous",
                    "Mochakk",
                    Some("Tech House"),
                    Some(128.0),
                ),
                t(
                    "c.mp3",
                    "Hypnotized",
                    "Purple Disco Machine",
                    Some("House"),
                    None,
                ),
                t("d.wav", "Afraid", "Black Coffee", None, Some(122.0)),
            ],
            0,
        )
        .unwrap();
        tx.commit().unwrap();
        conn.execute(
            "UPDATE track SET rating = 4 WHERE rel_path IN ('a.wav', 'c.mp3')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn playlist_filter_and_position_order() {
        let mut conn = seed();
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM track ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let (p, _) = crate::manual_playlists::create(&mut conn, "Set", None, false, 1).unwrap();
        crate::manual_playlists::add_tracks(&mut conn, p, &[ids[2], ids[0]], 2).unwrap();
        let page = list_tracks(
            &conn,
            &TrackQuery {
                playlist: Some(p),
                sort: SortColumn::Position,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(page.total, 2);
        let got: Vec<i64> = page.rows.iter().map(|r| r.id.0).collect();
        assert_eq!(got, vec![ids[2], ids[0]], "na ordem da playlist");
    }

    #[test]
    fn folder_filter_includes_subfolders_and_tree_counts() {
        let conn = seed();
        conn.execute(
            "UPDATE track SET rel_path = 'House/' || rel_path WHERE rel_path IN ('a.wav','b.mp3')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE track SET rel_path = 'House/Deep/' || rel_path WHERE rel_path = 'c.mp3'",
            [],
        )
        .unwrap();
        let source = conn
            .query_row("SELECT id FROM source", [], |r| r.get(0))
            .unwrap();
        let in_folder = |path: &str| {
            let q = TrackQuery {
                folder: Some(FolderFilter {
                    source,
                    path: path.into(),
                }),
                ..Default::default()
            };
            list_tracks(&conn, &q).unwrap().total
        };
        assert_eq!(in_folder("House"), 3);
        assert_eq!(in_folder("House/Deep"), 1);
        assert_eq!(in_folder("Hou"), 0, "prefixo parcial não é pasta");
        assert_eq!(in_folder(""), 4);
        let tree = folder_tree(&conn).unwrap();
        assert_eq!(tree[0].tracks, 4);
        let got: Vec<_> = tree[0]
            .folders
            .iter()
            .map(|f| (f.path.as_str(), f.tracks))
            .collect();
        assert_eq!(got, [("House", 3), ("House/Deep", 1)]);
    }

    #[test]
    fn excluded_source_leaves_the_workflow_but_keeps_its_data() {
        let conn = seed();
        conn.execute("UPDATE track SET bpm = 99 WHERE rel_path = 'a.wav'", [])
            .unwrap();
        let all = TrackQuery::default();
        assert_eq!(list_tracks(&conn, &all).unwrap().total, 4);

        crate::library::set_source_excluded(&conn, "/m", true).unwrap();
        assert_eq!(list_tracks(&conn, &all).unwrap().total, 0);
        assert_eq!(crate::library::stats(&conn).unwrap().total, 0);
        assert_eq!(folder_tree(&conn).unwrap().len(), 0);
        assert!(
            genres_with_counts(&conn)
                .unwrap()
                .iter()
                .all(|g| g.tracks == 0)
        );
        let n: i64 = conn
            .query_row("SELECT count(*) FROM track", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 4, "as faixas continuam guardadas");

        // Adicionar a pasta de novo devolve tudo, com o que já tinha sido analisado.
        crate::library::ensure_source(&conn, "/m", 1).unwrap();
        assert_eq!(list_tracks(&conn, &all).unwrap().total, 4);
        let bpm: f64 = conn
            .query_row("SELECT bpm FROM track WHERE rel_path = 'a.wav'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!((bpm - 99.0).abs() < f64::EPSILON);
    }

    #[test]
    fn advanced_filters_combine_with_or_inside_and_and_between_groups() {
        let conn = seed();
        let genre = |n: &str| -> GenreId {
            GenreId(
                conn.query_row(
                    "SELECT id FROM genre WHERE name = ?1 COLLATE NOCASE",
                    [n],
                    |r| r.get(0),
                )
                .unwrap(),
            )
        };
        let t = |q: TrackQuery| {
            let mut v = titles(&conn, &q);
            v.sort();
            v
        };
        // Dois gêneros: "ou".
        let both = t(TrackQuery {
            genres: vec![genre("Tech House"), genre("House")],
            ..Default::default()
        });
        assert_eq!(both, ["Hypnotized", "Jealous", "Losing It"]);
        // Artistas: nome exato sem diferenciar caixa.
        let by_artist = t(TrackQuery {
            artists: vec!["fisher".into(), "MOCHAKK".into()],
            ..Default::default()
        });
        assert_eq!(by_artist, ["Jealous", "Losing It"]);
        // Faixas de BPM: várias, e as faixas sem BPM ficam de fora.
        let bpm = t(TrackQuery {
            bpm_ranges: vec![(121.0, 123.0), (127.0, 129.0)],
            ..Default::default()
        });
        assert_eq!(bpm, ["Afraid", "Jealous"]);
        // Grupos diferentes combinam com "e".
        let both_groups = t(TrackQuery {
            genres: vec![genre("Tech House")],
            bpm_ranges: vec![(127.0, 129.0)],
            ..Default::default()
        });
        assert_eq!(both_groups, ["Jealous"]);

        // Notas: "ou" entre elas (0 = sem nota).
        let rated = t(TrackQuery {
            ratings: vec![4],
            ..Default::default()
        });
        assert_eq!(rated, ["Hypnotized", "Losing It"]);
        let rated_or_none = t(TrackQuery {
            ratings: vec![4, 0],
            ..Default::default()
        });
        assert_eq!(rated_or_none.len(), 4);

        let common = common_bpms(&conn, 5).unwrap();
        assert_eq!(
            common.iter().map(|b| b.tracks).sum::<i64>(),
            3,
            "só as faixas com BPM"
        );
        assert!(common.iter().any(|b| b.bpm == 125));

        let list = artists(&conn, "", 10).unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(
            artists(&conn, "disco", 10).unwrap()[0].name,
            "Purple Disco Machine"
        );
    }

    fn titles(conn: &Connection, q: &TrackQuery) -> Vec<String> {
        list_tracks(conn, q)
            .unwrap()
            .rows
            .into_iter()
            .filter_map(|r| r.title)
            .collect()
    }

    fn search(conn: &Connection, s: &str) -> Vec<String> {
        titles(
            conn,
            &TrackQuery {
                search: s.into(),
                sort: SortColumn::Title,
                ..Default::default()
            },
        )
    }

    #[test]
    fn key_and_energy_filters() {
        let conn = seed();
        conn.execute(
            "UPDATE track SET musical_key = '8A', energy = 7 WHERE title = 'Losing It'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE track SET musical_key = '9A', energy = 3 WHERE title = 'Jealous'",
            [],
        )
        .unwrap();
        let t = |q: TrackQuery| {
            let mut v = titles(&conn, &q);
            v.sort();
            v
        };
        let keys = |k: &[&str]| TrackQuery {
            keys: k.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        };
        assert_eq!(t(keys(&["8a"])), ["Losing It"]);
        assert_eq!(t(keys(&["8A", "9A"])), ["Jealous", "Losing It"]);
        let energy = |a, b| TrackQuery {
            energy: Some((a, b)),
            ..Default::default()
        };
        assert_eq!(t(energy(6, 10)), ["Losing It"]);
        assert_eq!(t(energy(10, 1)), ["Jealous", "Losing It"]);
    }

    #[test]
    fn views_and_sort() {
        let conn = seed();
        let all = list_tracks(&conn, &TrackQuery::default()).unwrap();
        assert_eq!(all.total, 4);
        assert_eq!(all.rows[0].artist.as_deref(), Some("Black Coffee"));
        assert_eq!(
            titles(
                &conn,
                &TrackQuery {
                    view: View::NoGenre,
                    ..Default::default()
                }
            ),
            ["Afraid"]
        );
        assert_eq!(
            titles(
                &conn,
                &TrackQuery {
                    view: View::NoBpm,
                    ..Default::default()
                }
            ),
            ["Hypnotized"]
        );
        // BPM decrescente, vazio no fim.
        let by_bpm = titles(
            &conn,
            &TrackQuery {
                sort: SortColumn::Bpm,
                descending: true,
                ..Default::default()
            },
        );
        assert_eq!(by_bpm, ["Jealous", "Losing It", "Afraid", "Hypnotized"]);
    }

    #[test]
    fn search_syntax() {
        let conn = seed();
        assert_eq!(search(&conn, "fish"), ["Losing It"]);
        assert_eq!(search(&conn, "purple disco"), ["Hypnotized"]);
        assert_eq!(search(&conn, "bpm:124-128"), ["Jealous", "Losing It"]);
        assert_eq!(search(&conn, "bpm:125"), ["Losing It"]);
        assert_eq!(search(&conn, "genero:tech_house nota>=4"), ["Losing It"]);
        assert_eq!(search(&conn, "sem:genero"), ["Afraid"]);
        // Nenhuma faixa do exemplo tem capa.
        assert_eq!(search(&conn, "sem:capa").len(), search(&conn, "").len());
        assert_eq!(search(&conn, "formato:wav"), ["Afraid", "Losing It"]);
        // Aspas e operadores do FTS não quebram a consulta.
        assert_eq!(search(&conn, "\"jeal OR"), Vec::<String>::new());
    }

    #[test]
    fn genre_counts() {
        let conn = seed();
        let g = genres_with_counts(&conn).unwrap();
        let th = g.iter().find(|g| g.name == "Tech House").unwrap();
        assert_eq!(th.tracks, 2);
    }
}

/// Contrato com a UI: o JSON exatamente como `app/ui/src/lib/ipc` envia.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod ipc_contract {
    use super::*;

    #[test]
    fn deserializes_ui_query() {
        let q: TrackQuery = serde_json::from_str(
            r#"{"view":"no-genre","genre":3,"search":"bpm:120-128","sort":"bpm",
                "descending":true,"offset":200,"limit":200}"#,
        )
        .unwrap();
        assert_eq!(
            (q.view, q.genre, q.sort),
            (View::NoGenre, Some(GenreId(3)), SortColumn::Bpm)
        );
        let q: TrackQuery = serde_json::from_str(r#"{"view":"all","genre":null}"#).unwrap();
        assert_eq!(q.limit, 0);
    }

    #[test]
    fn serializes_row_fields_the_ui_reads() {
        let row = TrackRow {
            id: TrackId(1),
            rel_path: "a.wav".into(),
            title: None,
            artist: None,
            album: None,
            version: None,
            genre_id: Some(GenreId(2)),
            genre: Some("House".into()),
            genre_color: None,
            genre_state: GenreState::Confirmed,
            rating: 3,
            bpm: Some(125.0),
            key: None,
            year: None,
            comment: None,
            duration_ms: None,
            format: "wav".into(),
            bitrate: None,
            status: "ok".into(),
            dirty: true,
            review: false,
            artwork: Some("abc".into()),
            energy: Some(7),
            lufs: Some(-8.5),
        };
        let v = serde_json::to_value(&row).unwrap();
        assert_eq!(v["artwork"], "abc");
        assert_eq!(v["energy"], 7);
        assert_eq!(v["lufs"], -8.5);
        assert_eq!(v["id"], 1);
        assert_eq!(v["genre_id"], 2);
        assert_eq!(v["genre_state"], "confirmed");
        assert_eq!(v["dirty"], true);
        assert_eq!(v["key"], serde_json::Value::Null);
    }
}
