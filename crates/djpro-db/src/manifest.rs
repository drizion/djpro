//! Manifesto portátil (spec §7.8): leva metadados, cues, beatgrid e sugestões de uma biblioteca
//! para outra **pela assinatura da faixa**, não pelo caminho nem pelo nome do arquivo.
//!
//! O arquivo é JSON, sem áudio e sem caminhos (só o nome do arquivo, para exibir). Ao importar,
//! cada entrada é casada com as faixas já escaneadas da biblioteca de destino, da mais exata para
//! a mais tolerante:
//!
//! 1. `audio_hash`: o mesmo áudio decodificado (vale mesmo com tags ou nome diferentes);
//! 2. `file_hash`: o mesmo arquivo, byte a byte;
//! 3. fingerprint: a mesma música em outra codificação (ex.: WAV e MP3), com duração parecida.
//!
//! Importar **nunca apaga nada**. Por padrão só preenche o que está vazio; com `overwrite`
//! troca também os valores diferentes. Cues já marcados na faixa nunca são sobrescritos.

use std::collections::{BTreeMap, HashMap, HashSet};

use djpro_core::{history::Origin, ids::TrackId};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    cues::{self, NewCue},
    duplicates::{SAME_SONG_COVERAGE, decode_fp, encode_fp},
    edit::{self, ActionSummary, Edit, Field},
    suggestions::{self, NewSuggestion},
};

pub const FORMAT: &str = "djpro-manifest";
pub const VERSION: u32 = 1;
/// Durações que diferem mais que isto não são a mesma gravação (os cues não se aplicariam).
const MAX_DURATION_DIFF_MS: i64 = 1_500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub created_at: i64,
    pub tracks: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// Nome do arquivo de origem, só para mostrar na prévia.
    pub name: String,
    pub audio_hash: Option<String>,
    pub file_hash: Option<String>,
    /// Fingerprint (itens `u32` little-endian) em hexadecimal.
    pub fingerprint: Option<String>,
    pub duration_ms: Option<i64>,
    /// Metadados não vazios, pela chave do campo (`title`, `bpm`, `genre`...).
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(default)]
    pub suggestions: Vec<SuggestionEntry>,
    #[serde(default)]
    pub cues: Vec<CueEntry>,
}

/// Dado derivado em texto (ex.: o beatgrid em JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub module: String,
    pub version: String,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestionEntry {
    pub module: String,
    pub version: String,
    pub field: String,
    pub value_json: String,
    pub confidence: f32,
    pub alternatives_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CueEntry {
    /// `hot`, `memory` ou `loop` (manifestos antigos não têm loops; leitores antigos os ignoram).
    pub kind: String,
    /// Letra A–H dos hot cues e hot loops.
    pub slot: Option<String>,
    /// Posição no arquivo de origem, em ms.
    pub position_ms: i64,
    /// Duração dos loops, em ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_ms: Option<i64>,
    pub label: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ExportReport {
    pub exported: usize,
    /// Faixas sem assinatura calculada: ficam de fora, pois não há como reconhecê-las depois.
    pub without_signature: usize,
}

fn to_hex(b: &[u8]) -> String {
    use std::fmt::Write;
    b.iter()
        .fold(String::with_capacity(b.len() * 2), |mut s, x| {
            let _ = write!(s, "{x:02x}");
            s
        })
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Monta o manifesto com todas as faixas presentes que têm assinatura.
///
/// # Errors
/// Falha de banco.
pub fn export(conn: &Connection, now: i64) -> Result<(Manifest, ExportReport)> {
    let (m, report, _) = export_with_ids(conn, now, false)?;
    Ok((m, report))
}

/// Como [`export`], mas devolve também o id local da faixa de cada entrada (mesma ordem de
/// `Manifest::tracks`). O pacote portátil usa os ids para ligar playlists e áudio às entradas.
/// Com `include_unsigned`, faixas sem assinatura também entram (só com metadados e cues): servem
/// quando o arquivo vai junto e o casamento é pelo caminho; continuam contadas em
/// `without_signature`.
///
/// # Errors
/// Falha de banco.
#[allow(clippy::too_many_lines)]
pub fn export_with_ids(
    conn: &Connection,
    now: i64,
    include_unsigned: bool,
) -> Result<(Manifest, ExportReport, Vec<TrackId>)> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.rel_path, t.duration_ms, t.title, t.artist, t.album, t.version, g.name,
            t.rating, t.bpm, t.musical_key, t.year, t.comment,
            s.audio_hash, s.file_hash, s.fingerprint
         FROM track t
         LEFT JOIN genre g ON g.id = t.genre_id
         LEFT JOIN track_signature s ON s.track_id = t.id
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let mut rows = stmt.query([])?;
    let mut report = ExportReport::default();
    let mut tracks = Vec::new();
    let mut ids = Vec::new();
    while let Some(r) = rows.next()? {
        let id = TrackId(r.get(0)?);
        let rel: String = r.get(1)?;
        let audio_hash: Option<String> = r.get(13)?;
        let file_hash: Option<String> = r.get(14)?;
        let fingerprint: Option<Vec<u8>> = r.get(15)?;
        let fingerprint = fingerprint.filter(|f| !f.is_empty()).map(|f| to_hex(&f));
        if audio_hash.is_none() && file_hash.is_none() && fingerprint.is_none() {
            report.without_signature += 1;
            if !include_unsigned {
                continue;
            }
        }
        let mut fields = BTreeMap::new();
        let mut put = |key: &str, v: Option<String>| {
            if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
                fields.insert(key.to_owned(), v);
            }
        };
        put("title", r.get(3)?);
        put("artist", r.get(4)?);
        put("album", r.get(5)?);
        put("version", r.get(6)?);
        put("genre", r.get(7)?);
        put(
            "rating",
            Some(r.get::<_, u8>(8)?)
                .filter(|n| *n > 0)
                .map(|n| n.to_string()),
        );
        put(
            "bpm",
            r.get::<_, Option<f64>>(9)?.map(|b| format!("{b:.2}")),
        );
        put("key", r.get(10)?);
        put("year", r.get::<_, Option<i32>>(11)?.map(|y| y.to_string()));
        put("comment", r.get(12)?);

        let mut a = conn.prepare_cached(
            "SELECT module_id, module_version, kind, blob FROM analysis_artifact WHERE track_id = ?1",
        )?;
        let artifacts = a
            .query_map([id.0], |x| {
                Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get::<_, Vec<u8>>(3)?))
            })?
            .filter_map(Result::ok)
            .filter_map(|(module, version, kind, blob)| {
                Some(Artifact {
                    module,
                    version,
                    kind,
                    text: String::from_utf8(blob).ok()?,
                })
            })
            .collect();
        let mut s = conn.prepare_cached(
            "SELECT module_id, module_version, field, value_json, confidence, alternatives_json
             FROM suggestion WHERE track_id = ?1 AND state = 'pending'",
        )?;
        let suggestions = s
            .query_map([id.0], |x| {
                Ok(SuggestionEntry {
                    module: x.get(0)?,
                    version: x.get(1)?,
                    field: x.get(2)?,
                    value_json: x.get(3)?,
                    #[allow(clippy::cast_possible_truncation)]
                    confidence: x.get::<_, f64>(4)? as f32,
                    alternatives_json: x.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let cue_list = cues::list(conn, id)?
            .into_iter()
            .filter(|c| c.state == "active" && matches!(c.kind.as_str(), "hot" | "memory" | "loop"))
            .map(|c| CueEntry {
                kind: c.kind,
                slot: c.slot,
                position_ms: c.position_ms,
                length_ms: c.length_ms,
                label: c.label,
                color: c.color,
            })
            .collect();
        tracks.push(Entry {
            name: rel.rsplit('/').next().unwrap_or(&rel).to_owned(),
            audio_hash,
            file_hash,
            fingerprint,
            duration_ms: r.get(2)?,
            fields,
            artifacts,
            suggestions,
            cues: cue_list,
        });
        ids.push(id);
        report.exported += 1;
    }
    Ok((
        Manifest {
            format: FORMAT.into(),
            version: VERSION,
            created_at: now,
            tracks,
        },
        report,
        ids,
    ))
}

/// O manifesto como texto JSON.
///
/// # Errors
/// Falha ao serializar (não ocorre com dados válidos).
pub fn to_json(m: &Manifest) -> Result<String> {
    serde_json::to_string(m).map_err(|_| Error::Invalid {
        field: "manifest",
        value: "serialize".into(),
    })
}

/// Lê e valida um manifesto.
///
/// # Errors
/// Texto que não é um manifesto DJPro, ou de uma versão mais nova que esta.
pub fn parse(json: &str) -> Result<Manifest> {
    let m: Manifest = serde_json::from_str(json).map_err(|_| Error::Invalid {
        field: "manifest",
        value: "json".into(),
    })?;
    if m.format != FORMAT || m.version > VERSION {
        return Err(Error::Invalid {
            field: "manifest",
            value: format!("{} v{}", m.format, m.version),
        });
    }
    Ok(m)
}

/// Com qual critério a entrada foi casada com a faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    AudioHash,
    FileHash,
    Fingerprint,
}

#[derive(Debug, Clone, Serialize)]
pub struct Match {
    /// Índice da entrada no manifesto.
    pub entry: usize,
    pub track: TrackId,
    pub level: Level,
}

struct Local {
    id: TrackId,
    duration_ms: Option<i64>,
    fingerprint: Vec<u32>,
}

/// Casa cada entrada do manifesto com as faixas da biblioteca. Cada faixa local recebe no máximo
/// uma entrada (a primeira que casar). Várias faixas locais com o mesmo áudio recebem a mesma.
///
/// `similar` compara duas fingerprints (0.0 a 1.0; `djpro_analysis::signature::coverage`).
///
/// # Errors
/// Falha de banco.
pub fn match_entries(
    conn: &Connection,
    manifest: &Manifest,
    similar: &dyn Fn(&[u32], &[u32]) -> f32,
) -> Result<Vec<Match>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.duration_ms, s.audio_hash, s.file_hash, s.fingerprint
         FROM track t LEFT JOIN track_signature s ON s.track_id = t.id
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)",
    )?;
    let mut by_audio: HashMap<String, Vec<TrackId>> = HashMap::new();
    let mut by_file: HashMap<String, Vec<TrackId>> = HashMap::new();
    let mut locals: Vec<Local> = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let id = TrackId(r.get(0)?);
        if let Some(h) = r.get::<_, Option<String>>(2)? {
            by_audio.entry(h).or_default().push(id);
        }
        if let Some(h) = r.get::<_, Option<String>>(3)? {
            by_file.entry(h).or_default().push(id);
        }
        if let Some(fp) = r.get::<_, Option<Vec<u8>>>(4)?.filter(|f| !f.is_empty()) {
            locals.push(Local {
                id,
                duration_ms: r.get(1)?,
                fingerprint: decode_fp(&fp),
            });
        }
    }
    // Índice invertido pelo prefixo de 16 bits dos itens, para não comparar tudo com tudo.
    let mut index: HashMap<u16, Vec<usize>> = HashMap::new();
    for (n, l) in locals.iter().enumerate() {
        for k in prefixes(&l.fingerprint) {
            index.entry(k).or_default().push(n);
        }
    }

    let mut claimed: HashSet<TrackId> = HashSet::new();
    let mut out = Vec::new();
    for (i, e) in manifest.tracks.iter().enumerate() {
        if let Some(ids) = e.audio_hash.as_ref().and_then(|h| by_audio.get(h))
            && claim(&mut claimed, &mut out, i, ids, Level::AudioHash)
        {
            continue;
        }
        if let Some(ids) = e.file_hash.as_ref().and_then(|h| by_file.get(h))
            && claim(&mut claimed, &mut out, i, ids, Level::FileHash)
        {
            continue;
        }
        let Some(fp) = e
            .fingerprint
            .as_deref()
            .and_then(from_hex)
            .map(|b| decode_fp(&b))
        else {
            continue;
        };
        let keys = prefixes(&fp);
        let mut hits: HashMap<usize, usize> = HashMap::new();
        for k in &keys {
            // Prefixos muito comuns (silêncio) não ajudam a achar candidatos.
            let Some(list) = index.get(k).filter(|l| l.len() <= 200) else {
                continue;
            };
            for &n in list {
                *hits.entry(n).or_default() += 1;
            }
        }
        let best = hits
            .into_iter()
            .filter(|&(n, h)| h * 10 >= keys.len().min(prefixes(&locals[n].fingerprint).len()))
            .filter(|&(n, _)| !claimed.contains(&locals[n].id))
            .filter(|&(n, _)| match (e.duration_ms, locals[n].duration_ms) {
                (Some(a), Some(b)) => (a - b).abs() <= MAX_DURATION_DIFF_MS,
                _ => true,
            })
            .map(|(n, _)| (n, similar(&fp, &locals[n].fingerprint)))
            .filter(|&(_, c)| c >= SAME_SONG_COVERAGE)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        if let Some((n, _)) = best {
            claim(
                &mut claimed,
                &mut out,
                i,
                &[locals[n].id],
                Level::Fingerprint,
            );
        }
    }
    Ok(out)
}

/// Marca como casadas as faixas ainda livres de `ids`; `true` se alguma foi.
fn claim(
    claimed: &mut HashSet<TrackId>,
    out: &mut Vec<Match>,
    entry: usize,
    ids: &[TrackId],
    level: Level,
) -> bool {
    let mut any = false;
    for &track in ids {
        if claimed.insert(track) {
            out.push(Match {
                entry,
                track,
                level,
            });
            any = true;
        }
    }
    any
}

fn prefixes(fp: &[u32]) -> Vec<u16> {
    #[allow(clippy::cast_possible_truncation)]
    let mut k: Vec<u16> = fp.iter().map(|&x| (x >> 16) as u16).collect();
    k.sort_unstable();
    k.dedup();
    k
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Options {
    /// Troca também os valores diferentes. Padrão: só preenche o que está vazio.
    #[serde(default)]
    pub overwrite: bool,
}

/// O que a importação faria, já calculado. Serve para a prévia e para aplicar.
#[derive(Debug, Default)]
pub struct Work {
    edits: Vec<(TrackId, Vec<Edit>)>,
    cues: Vec<(TrackId, NewCue)>,
    artifacts: Vec<(TrackId, Artifact)>,
    suggestions: Vec<(TrackId, SuggestionEntry)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub tracks_changed: usize,
    pub fields: usize,
    pub cues: usize,
    pub beatgrids: usize,
    pub suggestions: usize,
}

impl Work {
    #[must_use]
    pub fn preview(&self) -> Preview {
        let mut touched: HashSet<TrackId> = HashSet::new();
        touched.extend(self.edits.iter().map(|(t, _)| *t));
        touched.extend(self.cues.iter().map(|(t, _)| *t));
        touched.extend(self.artifacts.iter().map(|(t, _)| *t));
        touched.extend(self.suggestions.iter().map(|(t, _)| *t));
        Preview {
            tracks_changed: touched.len(),
            fields: self.edits.iter().map(|(_, e)| e.len()).sum(),
            cues: self.cues.len(),
            beatgrids: self.artifacts.len(),
            suggestions: self.suggestions.len(),
        }
    }
}

/// Valor aceito pelo campo? (Valores inválidos de um manifesto estragado são ignorados.)
fn plausible(field: Field, v: &str) -> bool {
    match field {
        Field::Bpm => v.parse::<f64>().is_ok_and(|n| (40.0..=300.0).contains(&n)),
        Field::Rating => v.parse::<u8>().is_ok_and(|n| n <= 5),
        Field::Year => v.parse::<i32>().is_ok_and(|n| (1900..=2100).contains(&n)),
        Field::Energy => v.parse::<u8>().is_ok_and(|n| (1..=10).contains(&n)),
        Field::Lufs => v.parse::<f64>().is_ok_and(|n| (-70.0..=0.0).contains(&n)),
        // Ids de capa são locais à área de trabalho: não viajam no manifesto.
        Field::Review | Field::Artwork => false,
        _ => !v.trim().is_empty(),
    }
}

/// Valor atual do campo como texto; vazio (ou nota 0) vira `None`.
fn current(conn: &Connection, id: TrackId, field: Field) -> Result<Option<String>> {
    let col = match field {
        Field::Title => "title",
        Field::Artist => "artist",
        Field::Album => "album",
        Field::Version => "version",
        Field::Genre => "(SELECT name FROM genre WHERE id = track.genre_id)",
        Field::Rating => "CAST(rating AS TEXT)",
        Field::Bpm => "CAST(bpm AS TEXT)",
        Field::Key => "musical_key",
        Field::Year => "CAST(year AS TEXT)",
        Field::Comment => "comment",
        Field::Energy => "CAST(energy AS TEXT)",
        Field::Lufs => "CAST(lufs AS TEXT)",
        Field::Review | Field::Artwork => return Ok(None),
    };
    let v: Option<String> = conn.query_row(
        &format!("SELECT {col} FROM track WHERE id = ?1"),
        [id.0],
        |r| r.get(0),
    )?;
    Ok(v.filter(|v| !v.trim().is_empty() && v != "0"))
}

fn slot_number(slot: &str) -> Option<u8> {
    let c = slot.chars().next()?.to_ascii_uppercase();
    ('A'..='H').contains(&c).then(|| c as u8 - b'A')
}

/// Calcula o que mudaria em cada faixa casada, sem gravar nada.
///
/// # Errors
/// Falha de banco.
pub fn collect(
    conn: &Connection,
    manifest: &Manifest,
    matches: &[Match],
    options: Options,
) -> Result<Work> {
    let mut work = Work::default();
    for m in matches {
        let Some(entry) = manifest.tracks.get(m.entry) else {
            continue;
        };
        let mut edits = Vec::new();
        for (key, value) in &entry.fields {
            let Some(field) = Field::from_key(key).filter(|f| plausible(*f, value)) else {
                continue;
            };
            let have = current(conn, m.track, field)?;
            let differs = have.as_deref().is_none_or(|h| {
                if field == Field::Bpm {
                    h.parse::<f64>().ok() != value.parse::<f64>().ok()
                } else {
                    !h.eq_ignore_ascii_case(value)
                }
            });
            if differs && (options.overwrite || have.is_none()) {
                edits.push(Edit {
                    field,
                    value: Some(value.clone()),
                });
            }
        }
        if !edits.is_empty() {
            work.edits.push((m.track, edits));
        }

        let incoming: Vec<NewCue> = entry
            .cues
            .iter()
            .filter(|c| c.position_ms >= 0)
            .filter_map(|c| {
                let slot = match c.kind.as_str() {
                    "hot" => Some(c.slot.as_deref().and_then(slot_number)?),
                    "memory" => None,
                    "loop" => match c.slot.as_deref() {
                        Some(s) => Some(slot_number(s)?),
                        None => None,
                    },
                    _ => return None,
                };
                let length_ms = match c.kind.as_str() {
                    "loop" => Some(c.length_ms?),
                    _ => None,
                };
                Some(NewCue {
                    slot,
                    position_ms: c.position_ms,
                    length_ms,
                    label: c.label.clone(),
                    color: c.color.clone(),
                })
            })
            .collect();
        for c in cues::missing(conn, m.track, &incoming)? {
            work.cues.push((m.track, c));
        }

        for a in &entry.artifacts {
            let local = suggestions::artifact_version(conn, m.track, &a.module, &a.kind)?;
            let write = match local.as_deref() {
                None => true,
                // Um grid marcado à mão nunca é trocado por um detectado.
                Some("user") => options.overwrite && a.version == "user",
                Some(_) => options.overwrite,
            };
            if write {
                work.artifacts.push((m.track, a.clone()));
            }
        }
        for s in &entry.suggestions {
            let Some(field) = Field::from_key(&s.field) else {
                continue;
            };
            let pending: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM suggestion WHERE track_id = ?1 AND module_id = ?2
                                 AND field = ?3 AND state = 'pending')",
                params![m.track.0, s.module, field.key()],
                |r| r.get(0),
            )?;
            if !pending && current(conn, m.track, field)?.is_none() {
                work.suggestions.push((m.track, s.clone()));
            }
        }
    }
    Ok(work)
}

#[derive(Debug, Serialize)]
pub struct Applied {
    pub preview: Preview,
    pub metadata_action: Option<ActionSummary>,
    pub cues_action: Option<ActionSummary>,
}

/// Grava o trabalho calculado por [`collect`]. Metadados e cues entram no histórico (cada um
/// numa ação, desfazível); beatgrid e sugestões são dados derivados.
///
/// # Errors
/// Falha de banco.
pub fn apply(conn: &mut Connection, work: &Work, now: i64) -> Result<Applied> {
    let origin = Origin::Integration("manifest".into());
    let metadata_action = if work.edits.is_empty() {
        None
    } else {
        edit::apply_each(
            conn,
            &work.edits,
            "history-manifest",
            &origin,
            Some("integrations"),
            now,
        )?
    };
    let cues_action = cues::add_many(conn, &work.cues, &origin, now)?;
    for (track, a) in &work.artifacts {
        suggestions::save_artifact(
            conn,
            *track,
            &a.module,
            &a.version,
            &a.kind,
            a.text.as_bytes(),
        )?;
    }
    for (track, s) in &work.suggestions {
        let Some(field) = Field::from_key(&s.field) else {
            continue;
        };
        suggestions::save(
            conn,
            *track,
            &NewSuggestion {
                module: &s.module,
                version: &s.version,
                field,
                value_json: s.value_json.clone(),
                confidence: s.confidence,
                alternatives_json: s.alternatives_json.clone(),
            },
            now,
        )?;
    }
    Ok(Applied {
        preview: work.preview(),
        metadata_action,
        cues_action,
    })
}

/// Fingerprint em hexadecimal, como vai para o manifesto (útil para testes e ferramentas).
#[must_use]
pub fn fingerprint_hex(fp: &[u32]) -> String {
    to_hex(&encode_fp(fp))
}

/// Casa entradas do manifesto com faixas **pelo caminho** em que o arquivo foi colocado (usado
/// depois de extrair as músicas de um pacote: cada arquivo é a cópia exata da entrada, então não
/// precisa decodificar nada para reconhecer). Caminhos fora das pastas da biblioteca ou ainda não
/// escaneados ficam de fora.
///
/// # Errors
/// Falha de banco.
pub fn match_by_paths(
    conn: &Connection,
    placed: &[(usize, std::path::PathBuf)],
) -> Result<Vec<Match>> {
    let mut out = Vec::new();
    for (entry, path) in placed {
        let Some((source_id, rel)) = crate::relocate::source_of(conn, path)? else {
            continue;
        };
        let id: Option<i64> = conn
            .query_row(
                "SELECT id FROM track WHERE source_id = ?1 AND rel_path = ?2 AND status = 'ok'",
                params![source_id, rel],
                |r| r.get(0),
            )
            .ok();
        if let Some(id) = id {
            out.push(Match {
                entry: *entry,
                track: TrackId(id),
                level: Level::FileHash,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]
mod tests {
    use super::*;
    use crate::library::{ScannedTrack, ensure_source, upsert_scanned};

    fn scan(conn: &mut Connection, root: &str, files: &[&str]) {
        let src = ensure_source(conn, root, 0).unwrap();
        let tx = conn.transaction().unwrap();
        let tracks: Vec<ScannedTrack> = files
            .iter()
            .map(|f| ScannedTrack {
                rel_path: (*f).into(),
                quick_hash: (*f).into(),
                format: "wav".into(),
                duration_ms: Some(200_000),
                ..Default::default()
            })
            .collect();
        upsert_scanned(&tx, src, &tracks, 0).unwrap();
        tx.commit().unwrap();
    }

    fn sign(conn: &Connection, rel: &str, audio: Option<&str>, file: Option<&str>, fp: &[u32]) {
        let id: i64 = conn
            .query_row("SELECT id FROM track WHERE rel_path = ?1", [rel], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO track_signature (track_id, module_version, audio_hash, file_hash,
                fingerprint, computed_at) VALUES (?1, 'v', ?2, ?3, ?4, 0)",
            params![id, audio, file, encode_fp(fp)],
        )
        .unwrap();
    }

    fn id_of(conn: &Connection, rel: &str) -> TrackId {
        TrackId(
            conn.query_row("SELECT id FROM track WHERE rel_path = ?1", [rel], |r| {
                r.get(0)
            })
            .unwrap(),
        )
    }

    /// Fração de itens iguais, na mesma posição.
    fn similar(a: &[u32], b: &[u32]) -> f32 {
        let same = a.iter().zip(b).filter(|(x, y)| x == y).count();
        same as f32 / a.len().max(b.len()).max(1) as f32
    }

    #[test]
    fn analyses_follow_the_signature_not_the_name_or_folder() {
        let fp: Vec<u32> = (1..=40).map(|n| n * 0x0001_0001).collect();
        // Origem: o pendrive principal.
        let mut a = crate::open_in_memory().unwrap();
        scan(
            &mut a,
            "/principal",
            &["house/Song A.wav", "house/Outra.wav", "sem/Assin.wav"],
        );
        sign(&a, "house/Song A.wav", Some("H1"), Some("F1"), &fp);
        sign(&a, "house/Outra.wav", Some("H2"), Some("F2"), &[]);
        let song = id_of(&a, "house/Song A.wav");
        a.execute(
            "UPDATE track SET title='Song A', artist='Fisher', bpm=128.0, rating=4, musical_key='8A'
             WHERE id = ?1",
            [song.0],
        )
        .unwrap();
        crate::library::genre_get_or_create(&a, "Tech House").unwrap();
        a.execute(
            "UPDATE track SET genre_id = (SELECT id FROM genre WHERE name='Tech House') WHERE id = ?1",
            [song.0],
        )
        .unwrap();
        cues::add_many(
            &mut a,
            &[
                (
                    song,
                    NewCue {
                        slot: Some(0),
                        position_ms: 1000,
                        ..NewCue::default()
                    },
                ),
                (
                    song,
                    NewCue {
                        position_ms: 5000,
                        length_ms: Some(2000),
                        ..NewCue::default()
                    },
                ),
            ],
            &Origin::User,
            1,
        )
        .unwrap();
        suggestions::save_artifact(
            &a,
            song,
            "bpm",
            "bpm-2",
            "beatgrid",
            br#"{"first_beat_ms":120}"#,
        )
        .unwrap();
        let (manifest, report) = export(&a, 5).unwrap();
        assert_eq!(report.exported, 2);
        assert_eq!(report.without_signature, 1);
        let manifest = parse(&serde_json::to_string(&manifest).unwrap()).unwrap();

        // Destino: o pendrive de backup. Outra pasta, outro nome, mesma música; nada analisado.
        let mut b = crate::open_in_memory().unwrap();
        scan(
            &mut b,
            "/backup",
            &[
                "Backup/zzz faixa 01.mp3",
                "Backup/parecida.mp3",
                "Backup/nada.mp3",
            ],
        );
        sign(&b, "Backup/zzz faixa 01.mp3", Some("H1"), None, &[]);
        let mut near = fp.clone();
        near[0] = 0;
        sign(&b, "Backup/nada.mp3", None, None, &[9, 9, 9]);
        sign(
            &b,
            "Backup/parecida.mp3",
            Some("OUTRO"),
            Some("OUTRO"),
            &near,
        );
        b.execute(
            "UPDATE track SET rating = 2 WHERE rel_path = 'Backup/zzz faixa 01.mp3'",
            [],
        )
        .unwrap();

        let matches = match_entries(&b, &manifest, &similar).unwrap();
        let by_level = |l: Level| matches.iter().filter(|m| m.level == l).count();
        assert_eq!(
            by_level(Level::AudioHash),
            1,
            "casou pelo áudio, mesmo com outro nome"
        );
        // "Outra" não tem fingerprint nem hash igual: sem par. "parecida" casa pela fingerprint
        // com a entrada já usada? Não: a entrada de Song A já casou pelo áudio.
        assert_eq!(matches.len(), 1);

        let work = collect(&b, &manifest, &matches, Options::default()).unwrap();
        let p = work.preview();
        assert_eq!((p.cues, p.beatgrids), (2, 1));
        assert_eq!(
            p.fields, 5,
            "título, artista, gênero, BPM e tom; a nota já existe"
        );
        let applied = apply(&mut b, &work, 10).unwrap();
        assert!(applied.metadata_action.is_some() && applied.cues_action.is_some());

        let dst = id_of(&b, "Backup/zzz faixa 01.mp3");
        let (bpm, rating, title): (f64, u8, String) = b
            .query_row(
                "SELECT bpm, rating, title FROM track WHERE id = ?1",
                [dst.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!((bpm - 128.0).abs() < 1e-9);
        assert_eq!(rating, 2, "não sobrescreve sem pedir");
        assert_eq!(title, "Song A");
        assert_eq!(cues::list(&b, dst).unwrap().len(), 2);
        assert!(
            suggestions::artifact(&b, dst, "bpm", "beatgrid")
                .unwrap()
                .is_some()
        );
        assert!(edit::can_undo_redo(&b).unwrap().0);

        // Importar de novo não muda mais nada.
        let again = collect(&b, &manifest, &matches, Options::default())
            .unwrap()
            .preview();
        assert_eq!(again, Preview::default());
        // Com sobrescrever, a nota do manifesto vence.
        let over = collect(&b, &manifest, &matches, Options { overwrite: true })
            .unwrap()
            .preview();
        assert_eq!(over.fields, 1);
    }

    #[test]
    fn same_song_in_another_encoding_matches_by_fingerprint() {
        let fp: Vec<u32> = (1..=40).map(|n| n * 0x0001_0001).collect();
        let mut a = crate::open_in_memory().unwrap();
        scan(&mut a, "/a", &["x.wav"]);
        sign(&a, "x.wav", Some("WAV"), Some("WAVF"), &fp);
        a.execute("UPDATE track SET bpm = 126.0", []).unwrap();
        let (m, _) = export(&a, 0).unwrap();

        let mut b = crate::open_in_memory().unwrap();
        scan(&mut b, "/b", &["y.mp3", "z.mp3"]);
        let mut near = fp.clone();
        near[3] = 7;
        sign(&b, "y.mp3", Some("MP3"), Some("MP3F"), &near);
        sign(&b, "z.mp3", Some("Z"), Some("ZF"), &[5; 40]);
        let ms = match_entries(&b, &m, &similar).unwrap();
        assert_eq!(ms.len(), 1);
        assert_eq!(ms[0].level, Level::Fingerprint);
        assert_eq!(ms[0].track, id_of(&b, "y.mp3"));

        // Duração muito diferente: é outra gravação.
        b.execute(
            "UPDATE track SET duration_ms = 300000 WHERE rel_path = 'y.mp3'",
            [],
        )
        .unwrap();
        assert!(match_entries(&b, &m, &similar).unwrap().is_empty());
    }

    #[test]
    fn rejects_files_that_are_not_manifests() {
        assert!(parse("{}").is_err());
        assert!(parse(r#"{"format":"outro","version":1,"created_at":0,"tracks":[]}"#).is_err());
        assert!(
            parse(&format!(
                r#"{{"format":"{FORMAT}","version":99,"created_at":0,"tracks":[]}}"#
            ))
            .is_err()
        );
    }
}
