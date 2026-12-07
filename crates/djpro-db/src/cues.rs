//! Cue points e hot cues (spec §10.7.2–10.7.3).
//!
//! Os cues pertencem à **gravação** (a música), não ao arquivo: ficam em milissegundos da linha
//! do tempo canônica e cada arquivo tem um deslocamento (`track_recording.offset_ms`) em relação
//! a ela. A API fala em posição **no arquivo**; a conversão é feita aqui. Assim os cues de uma
//! gravação aparecem em todos os arquivos ligados a ela, no lugar certo.
//!
//! Loops (§10.7.2) são cues `loop` com duração (`length_ms`): com slot A–H são *hot loops* (ocupam
//! o slot como um hot cue), sem slot são loops de memória.
//!
//! Cada alteração é uma ação `cue` do histórico, na pilha do Ctrl+Z. As alterações guardam o
//! cue inteiro em JSON (campo `exists`): criar = `∅ → cue`, excluir = `cue → ∅`, mudar = `cue → cue`.

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::TrackId,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    edit::ActionSummary,
    history::{NewAction, record_in},
};

/// Cores padrão dos hot cues A–H (visíveis sobre a waveform nas cores do tema escuro).
pub const SLOT_COLORS: [&str; 8] = [
    "#FF4D5E", "#FF8A3D", "#FFC043", "#3DDC84", "#00C2A8", "#2E7CF6", "#7C5CFF", "#E85CD6",
];
/// Cor padrão dos cues de memória.
pub const MEMORY_COLOR: &str = "#F4F4F4";
/// Cor padrão dos loops de memória.
pub const LOOP_COLOR: &str = "#F5A623";
/// Maior loop aceito (64 tempos a 40 BPM dá 96 s; acima disso não é loop).
pub const LOOP_MAX_MS: i64 = 120_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub id: i64,
    /// `hot`, `memory` ou `loop`.
    pub kind: String,
    /// Letra A–H dos hot cues e hot loops.
    pub slot: Option<String>,
    /// Posição **no arquivo**, em ms.
    pub position_ms: i64,
    pub length_ms: Option<i64>,
    pub label: Option<String>,
    pub color: Option<String>,
    /// `active` ou `suggested` (sugerido por módulo, ainda não aceito).
    pub state: String,
}

/// Cue como está no banco (posição canônica).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    id: i64,
    recording_id: i64,
    kind: String,
    slot: Option<String>,
    position_ms: i64,
    length_ms: Option<i64>,
    label: Option<String>,
    color: Option<String>,
    origin: String,
    state: String,
}

#[allow(clippy::needless_pass_by_value)]
fn invalid(field: &'static str, value: impl ToString) -> Error {
    Error::Invalid {
        field,
        value: value.to_string(),
    }
}

/// Gravação da faixa e o deslocamento do arquivo. Cria a gravação (só dela) se ainda não existe.
pub fn ensure_recording(conn: &Connection, track: TrackId, now: i64) -> Result<(i64, i64)> {
    let found: Option<(i64, i64)> = conn
        .query_row(
            "SELECT recording_id, offset_ms FROM track_recording WHERE track_id = ?1",
            [track.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some(f) = found {
        return Ok(f);
    }
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM track WHERE id = ?1)",
        [track.0],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(invalid("track", track.0));
    }
    conn.execute("INSERT INTO recording (created_at) VALUES (?1)", [now])?;
    let rec = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO track_recording (track_id, recording_id, offset_ms) VALUES (?1, ?2, 0)",
        params![track.0, rec],
    )?;
    Ok((rec, 0))
}

/// Liga a faixa a uma gravação já existente (ex.: o MP3 convertido da mesma música), com o
/// deslocamento do arquivo em relação à linha do tempo canônica. Os cues da gravação passam a
/// aparecer nesta faixa.
pub fn link_to_recording(
    conn: &Connection,
    track: TrackId,
    recording: i64,
    offset_ms: i64,
    method: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO track_recording (track_id, recording_id, offset_ms, offset_method)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (track_id) DO UPDATE SET recording_id = excluded.recording_id,
            offset_ms = excluded.offset_ms, offset_method = excluded.offset_method",
        params![track.0, recording, offset_ms, method],
    )?;
    Ok(())
}

/// Cues da faixa, em posição de arquivo, por ordem de posição. Sem gravação, lista vazia.
pub fn list(conn: &Connection, track: TrackId) -> Result<Vec<Cue>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.kind, c.slot, c.position_ms + tr.offset_ms, c.length_ms, c.label, c.color, c.state
         FROM cue c JOIN track_recording tr ON tr.recording_id = c.recording_id
         WHERE tr.track_id = ?1
         ORDER BY c.position_ms + tr.offset_ms, c.id",
    )?;
    let rows = stmt.query_map([track.0], |r| {
        Ok(Cue {
            id: r.get(0)?,
            kind: r.get(1)?,
            slot: r.get(2)?,
            position_ms: r.get(3)?,
            length_ms: r.get(4)?,
            label: r.get(5)?,
            color: r.get(6)?,
            state: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn snapshot(tx: &Transaction<'_>, id: i64) -> Result<Option<Snapshot>> {
    Ok(tx
        .query_row(
            "SELECT id, recording_id, kind, slot, position_ms, length_ms, label, color, origin, state
             FROM cue WHERE id = ?1",
            [id],
            |r| {
                Ok(Snapshot {
                    id: r.get(0)?,
                    recording_id: r.get(1)?,
                    kind: r.get(2)?,
                    slot: r.get(3)?,
                    position_ms: r.get(4)?,
                    length_ms: r.get(5)?,
                    label: r.get(6)?,
                    color: r.get(7)?,
                    origin: r.get(8)?,
                    state: r.get(9)?,
                })
            },
        )
        .optional()?)
}

fn put(tx: &Transaction<'_>, s: &Snapshot) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO cue (id, recording_id, kind, slot, position_ms, length_ms, label, color, origin, state)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            s.id, s.recording_id, s.kind, s.slot, s.position_ms, s.length_ms, s.label, s.color,
            s.origin, s.state
        ],
    )?;
    Ok(())
}

fn json(s: &Snapshot) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// Registra a ação e devolve o resumo (as faixas afetadas = todos os arquivos da gravação).
fn finish(
    tx: &Transaction<'_>,
    recording: i64,
    key: &'static str,
    args: &serde_json::Value,
    change: Change,
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    let args = args.to_string();
    let id = record_in(
        tx,
        &NewAction {
            kind: ActionKind::Cue,
            origin,
            description_key: key,
            description_args_json: Some(&args),
            screen: Some("library"),
            at_unix: now,
        },
        &[change],
    )?;
    Ok(ActionSummary {
        id,
        description_key: key.to_owned(),
        args_json: Some(args),
        tracks: tracks_of(tx, recording)?,
    })
}

fn tracks_of(tx: &Transaction<'_>, recording: i64) -> Result<Vec<TrackId>> {
    let mut stmt = tx.prepare(
        "SELECT track_id FROM track_recording WHERE recording_id = ?1 ORDER BY track_id",
    )?;
    let ids = stmt
        .query_map([recording], |r| Ok(TrackId(r.get(0)?)))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

fn change(cue: i64, old: Option<&Snapshot>, new: Option<&Snapshot>) -> Change {
    Change {
        entity: Entity::Cue,
        entity_id: cue,
        field: "exists".into(),
        old_value: old.map(json),
        new_value: new.map(json),
    }
}

/// Duração de loop válida: de 10 ms a [`LOOP_MAX_MS`].
fn loop_length(length_ms: i64) -> Result<i64> {
    if (10..=LOOP_MAX_MS).contains(&length_ms) {
        Ok(length_ms)
    } else {
        Err(invalid("length", length_ms))
    }
}

/// Posição de arquivo → canônica.
fn canonical(position_ms: i64, offset: i64) -> Result<i64> {
    if position_ms < 0 {
        return Err(invalid("position", position_ms));
    }
    Ok(position_ms - offset)
}

// ---- Beatgrid marcado pelo usuário ----

/// Estado do beatgrid guardado no histórico: a versão do módulo que o gerou (`user` = à mão) e o
/// JSON do artefato. Assim, desfazer devolve também a versão detectada, não só o tempo.
fn beatgrid_state(conn: &Connection, track: TrackId) -> Result<Option<String>> {
    let Some(blob) = crate::suggestions::artifact(conn, track, "bpm", "beatgrid")? else {
        return Ok(None);
    };
    let version =
        crate::suggestions::artifact_version(conn, track, "bpm", "beatgrid")?.unwrap_or_default();
    Ok(Some(
        serde_json::json!({ "version": version, "blob": String::from_utf8_lossy(&blob) })
            .to_string(),
    ))
}

/// O usuário marca o tempo 1 (e o início de frase) da faixa, em ms do arquivo. Grava o beatgrid
/// como ajuste manual e registra a ação (desfazível) na mesma transação. `Ok(None)` se nada mudou.
///
/// O BPM não é guardado aqui: o grid é `first_beat_ms` + múltiplos do período do BPM da faixa.
/// Marcar como tempo 1 uma batida que já está no grid só muda qual batida abre o compasso.
pub fn set_beatgrid(
    conn: &mut Connection,
    track: TrackId,
    first_beat_ms: f64,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    if !first_beat_ms.is_finite() {
        return Err(invalid("first_beat_ms", first_beat_ms));
    }
    let ms = first_beat_ms.max(0.0);
    let tx = conn.transaction()?;
    let old = beatgrid_state(&tx, track)?;
    let blob = serde_json::json!({ "first_beat_ms": ms, "phrase_start_ms": ms, "manual": true })
        .to_string();
    crate::suggestions::save_artifact(&tx, track, "bpm", "user", "beatgrid", blob.as_bytes())?;
    let current = beatgrid_state(&tx, track)?;
    if old == current {
        return Ok(None);
    }
    let id = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Cue,
            origin,
            description_key: "history-beatgrid-set",
            description_args_json: None,
            screen: Some("library"),
            at_unix: now,
        },
        &[Change {
            entity: Entity::Track,
            entity_id: track.0,
            field: "beatgrid".into(),
            old_value: old,
            new_value: current,
        }],
    )?;
    tx.commit()?;
    Ok(Some(ActionSummary {
        id,
        description_key: "history-beatgrid-set".into(),
        args_json: None,
        tracks: vec![track],
    }))
}

/// Desfaz (`back`) ou refaz uma alteração de beatgrid: devolve o estado guardado (`None` = a
/// faixa não tinha beatgrid).
pub(crate) fn replay_beatgrid(
    tx: &Transaction<'_>,
    track: i64,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
) -> Result<()> {
    let target = if back { old } else { new };
    let Some(state) = target.and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok()) else {
        tx.execute(
            "DELETE FROM analysis_artifact
             WHERE track_id = ?1 AND module_id = 'bpm' AND kind = 'beatgrid'",
            [track],
        )?;
        return Ok(());
    };
    let version = state
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("user");
    let blob = state.get("blob").and_then(|v| v.as_str()).unwrap_or("{}");
    crate::suggestions::save_artifact(
        tx,
        TrackId(track),
        "bpm",
        version,
        "beatgrid",
        blob.as_bytes(),
    )
}

/// Cria (ou move) o hot cue do slot `A`–`H` para a posição do playhead. Com `length_ms`, o slot
/// guarda um *hot loop* daquela duração. O que ocupava o slot (cue ou loop) é substituído.
pub fn set_hot(
    conn: &mut Connection,
    track: TrackId,
    slot: char,
    position_ms: i64,
    length_ms: Option<i64>,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let slot = slot.to_ascii_uppercase();
    let Some(idx) = ('A'..='H').position(|c| c == slot) else {
        return Err(invalid("slot", slot));
    };
    let length_ms = length_ms.map(loop_length).transpose()?;
    let kind = if length_ms.is_some() { "loop" } else { "hot" };
    let (rec, offset) = ensure_recording(conn, track, now)?;
    let pos = canonical(position_ms, offset)?;
    let tx = conn.transaction()?;
    let existing: Option<i64> = tx
        .query_row(
            "SELECT id FROM cue WHERE recording_id = ?1 AND slot = ?2",
            params![rec, slot.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    let old = existing.map(|id| snapshot(&tx, id)).transpose()?.flatten();
    if old
        .as_ref()
        .is_some_and(|o| o.position_ms == pos && o.length_ms == length_ms)
    {
        return Ok(None);
    }
    let new = Snapshot {
        id: old.as_ref().map_or(0, |o| o.id),
        recording_id: rec,
        kind: kind.into(),
        slot: Some(slot.to_string()),
        position_ms: pos,
        length_ms,
        label: old.as_ref().and_then(|o| o.label.clone()),
        color: old
            .as_ref()
            .and_then(|o| o.color.clone())
            .or_else(|| Some(SLOT_COLORS[idx].into())),
        origin: origin.to_db(),
        state: "active".into(),
    };
    let new = insert_or_update(&tx, new)?;
    let summary = finish(
        &tx,
        rec,
        if length_ms.is_some() {
            "history-loop-set"
        } else {
            "history-cue-set"
        },
        &serde_json::json!({ "slot": slot.to_string() }),
        change(new.id, old.as_ref(), Some(&new)),
        origin,
        now,
    )?;
    tx.commit()?;
    Ok(Some(summary))
}

/// Grava o cue; se `id` é 0, cria e devolve com o id novo.
fn insert_or_update(tx: &Transaction<'_>, mut s: Snapshot) -> Result<Snapshot> {
    if s.id == 0 {
        tx.execute(
            "INSERT INTO cue (recording_id, kind, slot, position_ms, length_ms, label, color, origin, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![s.recording_id, s.kind, s.slot, s.position_ms, s.length_ms, s.label, s.color, s.origin, s.state],
        )?;
        s.id = tx.last_insert_rowid();
    } else {
        put(tx, &s)?;
    }
    Ok(s)
}

/// Cria um cue de memória (sem limite de quantidade).
pub fn add_memory(
    conn: &mut Connection,
    track: TrackId,
    position_ms: i64,
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    let (rec, offset) = ensure_recording(conn, track, now)?;
    let pos = canonical(position_ms, offset)?;
    let tx = conn.transaction()?;
    let new = insert_or_update(
        &tx,
        Snapshot {
            id: 0,
            recording_id: rec,
            kind: "memory".into(),
            slot: None,
            position_ms: pos,
            length_ms: None,
            label: None,
            color: Some(MEMORY_COLOR.into()),
            origin: origin.to_db(),
            state: "active".into(),
        },
    )?;
    let summary = finish(
        &tx,
        rec,
        "history-cue-add",
        &serde_json::json!({}),
        change(new.id, None, Some(&new)),
        origin,
        now,
    )?;
    tx.commit()?;
    Ok(summary)
}

/// Cria um loop de memória de `length_ms` a partir de `position_ms` (no arquivo).
pub fn add_loop(
    conn: &mut Connection,
    track: TrackId,
    position_ms: i64,
    length_ms: i64,
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    let length_ms = loop_length(length_ms)?;
    let (rec, offset) = ensure_recording(conn, track, now)?;
    let pos = canonical(position_ms, offset)?;
    let tx = conn.transaction()?;
    let new = insert_or_update(
        &tx,
        Snapshot {
            id: 0,
            recording_id: rec,
            kind: "loop".into(),
            slot: None,
            position_ms: pos,
            length_ms: Some(length_ms),
            label: None,
            color: Some(LOOP_COLOR.into()),
            origin: origin.to_db(),
            state: "active".into(),
        },
    )?;
    let summary = finish(
        &tx,
        rec,
        "history-loop-add",
        &serde_json::json!({}),
        change(new.id, None, Some(&new)),
        origin,
        now,
    )?;
    tx.commit()?;
    Ok(summary)
}

/// O que mudar num cue existente; `None` = não mexe.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Patch {
    /// Nova posição **no arquivo**.
    pub position_ms: Option<i64>,
    /// `Some(None)` apaga o nome.
    pub label: Option<Option<String>>,
    pub color: Option<String>,
    /// Nova duração (só loops).
    pub length_ms: Option<i64>,
}

/// Move, renomeia ou muda a cor de um cue.
pub fn update(
    conn: &mut Connection,
    cue: i64,
    patch: &Patch,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    let Some(old) = snapshot(&tx, cue)? else {
        return Err(invalid("cue", cue));
    };
    let offset: i64 = tx
        .query_row(
            "SELECT offset_ms FROM track_recording WHERE recording_id = ?1 ORDER BY track_id LIMIT 1",
            [old.recording_id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let mut new = old.clone();
    if let Some(p) = patch.position_ms {
        new.position_ms = canonical(p, offset)?;
    }
    if let Some(l) = &patch.label {
        new.label = l
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
    }
    if let Some(c) = &patch.color {
        if c.len() != 7 || !c.starts_with('#') || !c[1..].chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Err(invalid("color", c));
        }
        new.color = Some(c.clone());
    }
    if let Some(l) = patch.length_ms {
        if old.kind != "loop" {
            return Err(invalid("length", l));
        }
        new.length_ms = Some(loop_length(l)?);
    }
    if new == old {
        return Ok(None);
    }
    put(&tx, &new)?;
    let summary = finish(
        &tx,
        old.recording_id,
        "history-cue-update",
        &serde_json::json!({}),
        change(cue, Some(&old), Some(&new)),
        origin,
        now,
    )?;
    tx.commit()?;
    Ok(Some(summary))
}

/// Exclui o cue.
pub fn delete(conn: &mut Connection, cue: i64, origin: &Origin, now: i64) -> Result<ActionSummary> {
    let tx = conn.transaction()?;
    let Some(old) = snapshot(&tx, cue)? else {
        return Err(invalid("cue", cue));
    };
    tx.execute("DELETE FROM cue WHERE id = ?1", [cue])?;
    let summary = finish(
        &tx,
        old.recording_id,
        "history-cue-delete",
        &serde_json::json!({}),
        change(cue, Some(&old), None),
        origin,
        now,
    )?;
    tx.commit()?;
    Ok(summary)
}

/// Cue a importar de outro programa. Posição **no arquivo**, em ms.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewCue {
    /// Slot 0 (A) a 7 (H); `None` = memória.
    pub slot: Option<u8>,
    pub position_ms: i64,
    /// Duração, se é um loop.
    pub length_ms: Option<i64>,
    pub label: Option<String>,
    pub color: Option<String>,
}

/// Perto o bastante para valer como o mesmo cue de memória (o Rekordbox arredonda posições).
const SAME_CUE_MS: i64 = 50;

/// Dos cues vindos de fora, os que ainda não existem na faixa: hot cue de slot livre e memória
/// sem outra a menos de 50 ms. Nunca sobrescreve um cue que o usuário já marcou.
pub fn missing(conn: &Connection, track: TrackId, incoming: &[NewCue]) -> Result<Vec<NewCue>> {
    let have = list(conn, track)?;
    let mut out: Vec<NewCue> = Vec::new();
    for c in incoming {
        let dup = if let Some(n) = c.slot {
            let letter = char::from(b'A' + n.min(7)).to_string();
            have.iter()
                .any(|h| h.slot.as_deref() == Some(letter.as_str()))
                || out.iter().any(|o| o.slot == Some(n))
        } else {
            // Mesmo tipo (cue ou loop), quase no mesmo lugar e com quase a mesma duração.
            let near = |pos: i64, len: Option<i64>| {
                (pos - c.position_ms).abs() <= SAME_CUE_MS
                    && match (len, c.length_ms) {
                        (None, None) => true,
                        (Some(a), Some(b)) => (a - b).abs() <= SAME_CUE_MS,
                        _ => false,
                    }
            };
            have.iter()
                .any(|h| h.slot.is_none() && near(h.position_ms, h.length_ms))
                || out
                    .iter()
                    .any(|o| o.slot.is_none() && near(o.position_ms, o.length_ms))
        };
        let valid_len = c.length_ms.is_none_or(|l| loop_length(l).is_ok());
        if !dup && c.position_ms >= 0 && valid_len {
            out.push(c.clone());
        }
    }
    Ok(out)
}

/// Cria vários cues de uma vez (importação), como **uma** ação. Use [`missing`] antes para
/// não duplicar. `None` se não há nada a criar.
pub fn add_many(
    conn: &mut Connection,
    items: &[(TrackId, NewCue)],
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    if items.is_empty() {
        return Ok(None);
    }
    let mut prepared = Vec::with_capacity(items.len());
    for (track, c) in items {
        let (rec, offset) = ensure_recording(conn, *track, now)?;
        prepared.push((rec, canonical(c.position_ms, offset)?, c));
    }
    let tx = conn.transaction()?;
    let mut changes = Vec::with_capacity(prepared.len());
    let mut recordings: Vec<i64> = Vec::new();
    for (rec, pos, c) in prepared {
        let snap = insert_or_update(
            &tx,
            Snapshot {
                id: 0,
                recording_id: rec,
                kind: match (c.length_ms, c.slot) {
                    (Some(_), _) => "loop",
                    (None, Some(_)) => "hot",
                    (None, None) => "memory",
                }
                .into(),
                slot: c.slot.map(|n| char::from(b'A' + n.min(7)).to_string()),
                position_ms: pos,
                length_ms: c.length_ms,
                label: c.label.clone(),
                color: c.color.clone().or_else(|| {
                    Some(
                        match (c.slot, c.length_ms) {
                            (Some(n), _) => SLOT_COLORS[usize::from(n.min(7))],
                            (None, Some(_)) => LOOP_COLOR,
                            (None, None) => MEMORY_COLOR,
                        }
                        .into(),
                    )
                }),
                origin: origin.to_db(),
                state: "active".into(),
            },
        )?;
        changes.push(change(snap.id, None, Some(&snap)));
        if !recordings.contains(&rec) {
            recordings.push(rec);
        }
    }
    let args = serde_json::json!({ "count": changes.len() }).to_string();
    let id = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Cue,
            origin,
            description_key: "history-cue-import",
            description_args_json: Some(&args),
            screen: Some("integrations"),
            at_unix: now,
        },
        &changes,
    )?;
    let mut tracks = Vec::new();
    for r in recordings {
        tracks.extend(tracks_of(&tx, r)?);
    }
    tracks.sort_unstable();
    tracks.dedup();
    tx.commit()?;
    Ok(Some(ActionSummary {
        id,
        description_key: "history-cue-import".into(),
        args_json: Some(args),
        tracks,
    }))
}

/// Reaplica uma alteração de cue ao desfazer (`back`) ou refazer. Devolve as faixas afetadas.
pub(crate) fn replay_change(
    tx: &Transaction<'_>,
    id: i64,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
) -> Result<Vec<TrackId>> {
    let target = if back { old } else { new };
    let recording: Option<i64> = if let Some(j) = target {
        let s: Snapshot = serde_json::from_str(j).map_err(|_| invalid("cue", id))?;
        put(tx, &s)?;
        Some(s.recording_id)
    } else {
        let rec = snapshot(tx, id)?.map(|s| s.recording_id);
        tx.execute("DELETE FROM cue WHERE id = ?1", [id])?;
        rec
    };
    recording.map_or_else(|| Ok(Vec::new()), |r| tracks_of(tx, r))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{redo, undo},
        library::{ScannedTrack, ensure_source, upsert_scanned},
    };

    fn seed() -> Connection {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |n: &str| ScannedTrack {
            rel_path: n.into(),
            quick_hash: n.into(),
            format: "wav".into(),
            ..Default::default()
        };
        upsert_scanned(&tx, src, &[mk("a.wav"), mk("b.mp3")], 0).unwrap();
        tx.commit().unwrap();
        conn
    }

    fn first_beat(conn: &Connection, t: TrackId) -> Option<f64> {
        let blob = crate::suggestions::artifact(conn, t, "bpm", "beatgrid").unwrap()?;
        serde_json::from_slice::<serde_json::Value>(&blob).unwrap()["first_beat_ms"].as_f64()
    }

    #[test]
    fn beatgrid_set_is_undoable_and_restores_the_detected_grid() {
        let mut conn = seed();
        let t = TrackId(1);
        // Grid detectado pelo módulo de BPM (versão "1.0", não manual).
        let detected = br#"{"first_beat_ms":120.5,"phrase_start_ms":120.5}"#;
        crate::suggestions::save_artifact(&conn, t, "bpm", "1.0", "beatgrid", detected).unwrap();

        let a = set_beatgrid(&mut conn, t, 120.5 + 4.0 * 480.0, &Origin::User, 1)
            .unwrap()
            .unwrap();
        assert_eq!(a.description_key, "history-beatgrid-set");
        assert_eq!(a.tracks, vec![t]);
        assert_eq!(first_beat(&conn, t), Some(2040.5));
        // Marcar o mesmo ponto de novo não registra outra ação.
        assert!(
            set_beatgrid(&mut conn, t, 2040.5, &Origin::User, 2)
                .unwrap()
                .is_none()
        );

        undo(&mut conn, 3).unwrap().unwrap();
        assert_eq!(first_beat(&conn, t), Some(120.5));
        assert_eq!(
            crate::suggestions::artifact_version(&conn, t, "bpm", "beatgrid")
                .unwrap()
                .as_deref(),
            Some("1.0")
        );
        redo(&mut conn, 4).unwrap().unwrap();
        assert_eq!(first_beat(&conn, t), Some(2040.5));
    }

    #[test]
    fn beatgrid_set_without_a_previous_grid_is_removed_by_undo() {
        let mut conn = seed();
        let t = TrackId(2);
        set_beatgrid(&mut conn, t, 300.0, &Origin::User, 1)
            .unwrap()
            .unwrap();
        assert_eq!(first_beat(&conn, t), Some(300.0));
        undo(&mut conn, 2).unwrap().unwrap();
        assert_eq!(first_beat(&conn, t), None);
    }

    #[test]
    fn hot_memory_update_delete_with_undo_redo() {
        let mut conn = seed();
        let t = TrackId(1);
        assert_eq!(list(&conn, t).unwrap(), vec![]);

        set_hot(&mut conn, t, 'b', 30_000, None, &Origin::User, 1)
            .unwrap()
            .unwrap();
        set_hot(&mut conn, t, 'A', 10_000, None, &Origin::User, 2)
            .unwrap()
            .unwrap();
        add_memory(&mut conn, t, 20_000, &Origin::User, 3).unwrap();
        let cues = list(&conn, t).unwrap();
        assert_eq!(
            cues.iter().map(|c| c.position_ms).collect::<Vec<_>>(),
            [10_000, 20_000, 30_000]
        );
        assert_eq!(cues[0].slot.as_deref(), Some("A"));
        assert_eq!(cues[0].color.as_deref(), Some(SLOT_COLORS[0]));

        // Mover o hot cue B (mesmo slot) reaproveita o cue e não repete a mesma posição.
        assert!(
            set_hot(&mut conn, t, 'B', 30_000, None, &Origin::User, 4)
                .unwrap()
                .is_none()
        );
        set_hot(&mut conn, t, 'B', 35_000, None, &Origin::User, 5)
            .unwrap()
            .unwrap();
        assert_eq!(list(&conn, t).unwrap().len(), 3);

        let id = cues[1].id;
        update(
            &mut conn,
            id,
            &Patch {
                label: Some(Some("Break".into())),
                ..Patch::default()
            },
            &Origin::User,
            6,
        )
        .unwrap()
        .unwrap();
        assert_eq!(list(&conn, t).unwrap()[1].label.as_deref(), Some("Break"));
        delete(&mut conn, id, &Origin::User, 7).unwrap();
        assert_eq!(list(&conn, t).unwrap().len(), 2);

        // Desfaz tudo na ordem inversa e refaz.
        for _ in 0..6 {
            undo(&mut conn, 10).unwrap().unwrap();
        }
        assert_eq!(list(&conn, t).unwrap(), vec![]);
        for _ in 0..6 {
            redo(&mut conn, 11).unwrap().unwrap();
        }
        let again = list(&conn, t).unwrap();
        assert_eq!(
            again.iter().map(|c| c.position_ms).collect::<Vec<_>>(),
            [10_000, 35_000]
        );
    }

    #[test]
    fn cues_belong_to_the_recording_and_follow_the_file_offset() {
        let mut conn = seed();
        // O WAV (faixa 1) marca um cue em 10 s.
        set_hot(&mut conn, TrackId(1), 'A', 10_000, None, &Origin::User, 1).unwrap();
        let rec = ensure_recording(&conn, TrackId(1), 1).unwrap().0;

        // O MP3 (faixa 2) é a mesma gravação, com 50 ms de atraso do codificador.
        link_to_recording(&conn, TrackId(2), rec, 50, "manual").unwrap();
        let mp3 = list(&conn, TrackId(2)).unwrap();
        assert_eq!(mp3.len(), 1);
        assert_eq!(
            mp3[0].position_ms, 10_050,
            "posição no arquivo = canônica + deslocamento"
        );

        // Marcar no MP3 em 20,05 s vale 20 s na linha do tempo canônica, e aparece no WAV em 20 s.
        add_memory(&mut conn, TrackId(2), 20_050, &Origin::User, 2).unwrap();
        let wav = list(&conn, TrackId(1)).unwrap();
        assert_eq!(
            wav.iter().map(|c| c.position_ms).collect::<Vec<_>>(),
            [10_000, 20_000]
        );

        // A ação avisa todos os arquivos da gravação.
        let a = set_hot(&mut conn, TrackId(1), 'C', 5_000, None, &Origin::User, 3)
            .unwrap()
            .unwrap();
        assert_eq!(a.tracks, vec![TrackId(1), TrackId(2)]);
    }

    #[test]
    fn import_skips_existing_slots_and_near_duplicates_and_is_one_undoable_action() {
        let mut conn = seed();
        let t = TrackId(1);
        set_hot(&mut conn, t, 'A', 1_000, None, &Origin::User, 1).unwrap();
        add_memory(&mut conn, t, 30_000, &Origin::User, 2).unwrap();

        let cue = |slot, ms, label: Option<&str>, color: Option<&str>| NewCue {
            slot,
            position_ms: ms,
            length_ms: None,
            label: label.map(Into::into),
            color: color.map(Into::into),
        };
        let incoming = vec![
            cue(Some(0), 5_000, None, None),
            cue(Some(1), 6_000, Some("Drop"), Some("#00FF00")),
            cue(None, 30_020, None, None),
            cue(None, 45_000, None, None),
            cue(Some(1), 7_000, None, None),
        ];
        let fresh = missing(&conn, t, &incoming).unwrap();
        assert_eq!(
            fresh.iter().map(|c| c.position_ms).collect::<Vec<_>>(),
            [6_000, 45_000],
            "slot A ocupado, memória a 20 ms da existente e slot B repetido ficam de fora"
        );

        let items: Vec<_> = fresh.into_iter().map(|c| (t, c)).collect();
        let origin = Origin::Integration("rekordbox".into());
        let a = add_many(&mut conn, &items, &origin, 3).unwrap().unwrap();
        assert_eq!(
            (a.description_key.as_str(), a.tracks.len()),
            ("history-cue-import", 1)
        );
        let cues = list(&conn, t).unwrap();
        assert_eq!(cues.len(), 4);
        let b = cues
            .iter()
            .find(|c| c.slot.as_deref() == Some("B"))
            .unwrap();
        assert_eq!(b.color.as_deref(), Some("#00FF00"));
        assert!(
            add_many(&mut conn, &[], &Origin::User, 4)
                .unwrap()
                .is_none()
        );

        undo(&mut conn, 5).unwrap().unwrap();
        assert_eq!(
            list(&conn, t).unwrap().len(),
            2,
            "um único desfazer tira todos os importados"
        );
    }

    #[test]
    fn memory_loops_hot_loops_resize_and_import() {
        let mut conn = seed();
        let t = TrackId(1);
        // Loop de memória de 4 tempos a 128 BPM.
        add_loop(&mut conn, t, 60_000, 1_875, &Origin::User, 1).unwrap();
        // Hot loop no slot A; depois o slot vira hot cue de novo (substitui o loop).
        set_hot(&mut conn, t, 'A', 90_000, Some(3_750), &Origin::User, 2)
            .unwrap()
            .unwrap();
        let cues = list(&conn, t).unwrap();
        assert_eq!(
            cues.iter()
                .map(|c| (c.kind.as_str(), c.slot.as_deref(), c.length_ms))
                .collect::<Vec<_>>(),
            [
                ("loop", None, Some(1_875)),
                ("loop", Some("A"), Some(3_750))
            ]
        );
        assert_eq!(cues[0].color.as_deref(), Some(LOOP_COLOR));

        // Dobrar o loop de memória.
        let id = cues[0].id;
        let p = Patch {
            length_ms: Some(3_750),
            ..Patch::default()
        };
        update(&mut conn, id, &p, &Origin::User, 3)
            .unwrap()
            .unwrap();
        assert_eq!(list(&conn, t).unwrap()[0].length_ms, Some(3_750));

        set_hot(&mut conn, t, 'A', 90_000, None, &Origin::User, 4)
            .unwrap()
            .unwrap();
        let a = list(&conn, t)
            .unwrap()
            .into_iter()
            .find(|c| c.slot.as_deref() == Some("A"))
            .unwrap();
        assert_eq!((a.kind.as_str(), a.length_ms), ("hot", None));

        // Importar: o loop igual ao que existe é ignorado; um cue simples no mesmo ponto, não.
        let incoming = vec![
            NewCue {
                position_ms: 60_010,
                length_ms: Some(3_760),
                ..NewCue::default()
            },
            NewCue {
                position_ms: 60_000,
                ..NewCue::default()
            },
            NewCue {
                position_ms: 1_000,
                length_ms: Some(999_999),
                ..NewCue::default()
            },
        ];
        let fresh = missing(&conn, t, &incoming).unwrap();
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].length_ms, None);

        // Desfazer volta o hot loop e depois a duração original.
        undo(&mut conn, 5).unwrap().unwrap();
        undo(&mut conn, 5).unwrap().unwrap();
        let cues = list(&conn, t).unwrap();
        assert_eq!(cues[0].length_ms, Some(1_875));
        assert_eq!(cues[1].kind, "loop");
    }

    #[test]
    fn validation() {
        let mut conn = seed();
        assert!(set_hot(&mut conn, TrackId(1), 'I', 0, None, &Origin::User, 1).is_err());
        assert!(set_hot(&mut conn, TrackId(1), 'A', -5, None, &Origin::User, 1).is_err());
        assert!(set_hot(&mut conn, TrackId(1), 'A', 0, Some(0), &Origin::User, 1).is_err());
        assert!(add_loop(&mut conn, TrackId(1), 0, LOOP_MAX_MS + 1, &Origin::User, 1).is_err());
        assert!(set_hot(&mut conn, TrackId(99), 'A', 0, None, &Origin::User, 1).is_err());
        assert!(delete(&mut conn, 42, &Origin::User, 1).is_err());
        add_memory(&mut conn, TrackId(1), 1000, &Origin::User, 1).unwrap();
        let id = list(&conn, TrackId(1)).unwrap()[0].id;
        let grow = Patch {
            length_ms: Some(1_000),
            ..Patch::default()
        };
        assert!(
            update(&mut conn, id, &grow, &Origin::User, 2).is_err(),
            "cue simples não tem duração"
        );
        assert!(
            update(
                &mut conn,
                id,
                &Patch {
                    color: Some("vermelho".into()),
                    ..Patch::default()
                },
                &Origin::User,
                2
            )
            .is_err()
        );
        assert!(
            update(&mut conn, id, &Patch::default(), &Origin::User, 2)
                .unwrap()
                .is_none()
        );
    }
}
