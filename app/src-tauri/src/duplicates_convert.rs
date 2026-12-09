//! Duplicatas: "converter para MP3 320 e manter só ele" (spec §7.5 e §8).
//!
//! Para a mesma música em formatos diferentes (WAV, FLAC, AIFF, MP3 de vários bitrates): escolhe
//! o arquivo de **melhor qualidade** como origem, gera o MP3 320 a partir dele (ou aproveita um
//! MP3 320 que já exista no grupo), junta nele os **metadados** de todas as cópias (a base é a
//! que tem mais; as outras só preenchem o que falta) e manda o resto para a lixeira.
//!
//! Segurança: a origem é decodificada por inteiro antes (se estiver corrompida o grupo fica para
//! o DJ), o MP3 novo é verificado pela duração e decodificado por inteiro antes de qualquer
//! arquivo ir para a lixeira, e nada sobrescreve arquivo existente. Os MP3 criados e as cópias
//! apagadas entram no histórico (Ctrl+Z): primeiro volta a lixeira, depois somem os MP3.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    conversion::{self, Created},
    duplicates::{self, Group, Member},
    edit::{self, Edit, Field},
    writeback::{self, PendingTags},
};
use rayon::prelude::*;
use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    conversion::{cover_for, to_write},
    duplicates::Failure,
    duplicates_bulk::{BulkDone, SkippedGroup},
    error::{IpcError, IpcResult},
    file_pipeline,
    state::{AppState, guard},
};

/// Quantos grupos entram numa ação do histórico.
const BATCH_GROUPS: usize = 50;

/// Um grupo a converter, com a origem escolhida pelo DJ (sem escolha, a de melhor qualidade).
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Item {
    key: String,
    source: Option<TrackId>,
}

fn is_lossless(format: &str) -> bool {
    matches!(format, "wav" | "aiff" | "flac")
}

/// Posição de qualidade (maior = melhor): sem perdas, depois MP3 por bitrate, depois tamanho.
fn quality(m: &Member) -> (bool, u32, i64) {
    (is_lossless(&m.format), m.bitrate.unwrap_or(0), m.file_size)
}

/// O que fazer com um grupo.
#[derive(Debug)]
struct Plan<'a> {
    /// De onde sai o áudio (e que precisa estar íntegro).
    source: &'a Member,
    /// MP3 320 que já existe no grupo: se estiver íntegro, é ele que fica, sem converter.
    reuse: Option<&'a Member>,
    /// Quem fornece os metadados, do que tem mais para o que tem menos.
    meta_order: Vec<&'a Member>,
}

fn plan(group: &Group, source: Option<TrackId>) -> Option<Plan<'_>> {
    if !group.convertible {
        return None;
    }
    let best = group
        .members
        .iter()
        .max_by_key(|m| (quality(m), std::cmp::Reverse(m.id.0)))?;
    let source = source
        .and_then(|id| group.members.iter().find(|m| m.id == id))
        .unwrap_or(best);
    let reuse = group
        .members
        .iter()
        .filter(|m| m.format == "mp3" && m.bitrate.is_some_and(|b| b >= 320))
        .max_by_key(|m| (m.filled, std::cmp::Reverse(m.id.0)));
    let mut meta_order: Vec<&Member> = group.members.iter().collect();
    meta_order.sort_by_key(|m| (std::cmp::Reverse(m.filled), m.id.0));
    Some(Plan {
        source,
        reuse,
        meta_order,
    })
}

/// Onde gravar o MP3 320 novo: ao lado da origem, com o mesmo nome. Se a origem já é MP3 (ou o
/// nome está ocupado) o arquivo ganha o sufixo ` (320)` (e um número, se preciso): nada é
/// sobrescrito e a origem só vai para a lixeira depois que o novo estiver pronto.
fn target_path(source: &Path) -> Option<PathBuf> {
    let plain = djpro_audio::mp3::sibling_path(source);
    if plain != source && !plain.exists() {
        return Some(plain);
    }
    let stem = source.file_stem()?.to_string_lossy().into_owned();
    (1..=99).find_map(|n| {
        let tag = if n == 1 {
            " (320)".to_owned()
        } else {
            format!(" (320) {n}")
        };
        let p = source.with_file_name(format!("{stem}{tag}.mp3"));
        (!p.exists()).then_some(p)
    })
}

/// Junta os metadados: a base é a primeira da lista; as seguintes só preenchem o que falta.
fn merge_tags(order: &[&PendingTags]) -> Option<PendingTags> {
    let (first, rest) = order.split_first()?;
    let mut out = (*first).clone();
    for o in rest {
        out.title = out.title.take().or_else(|| o.title.clone());
        out.artist = out.artist.take().or_else(|| o.artist.clone());
        out.album = out.album.take().or_else(|| o.album.clone());
        out.version = out.version.take().or_else(|| o.version.clone());
        out.genre = out.genre.take().or_else(|| o.genre.clone());
        out.comment = out.comment.take().or_else(|| o.comment.clone());
        out.year = out.year.or(o.year);
        out.bpm = out.bpm.or(o.bpm);
        out.key = out.key.take().or_else(|| o.key.clone());
        if out.rating == 0 {
            out.rating = o.rating;
        }
        if out.artwork.is_none() {
            out.artwork.clone_from(&o.artwork);
        }
    }
    Some(out)
}

/// Edições que levam `current` (a faixa mantida) ao `merged`: só os campos que estavam vazios.
fn gap_edits(current: &PendingTags, merged: &PendingTags) -> Vec<Edit> {
    let mut out = Vec::new();
    let mut text = |field, cur: &Option<String>, new: &Option<String>| {
        if cur.is_none() && new.is_some() {
            out.push(Edit {
                field,
                value: new.clone(),
            });
        }
    };
    text(Field::Title, &current.title, &merged.title);
    text(Field::Artist, &current.artist, &merged.artist);
    text(Field::Album, &current.album, &merged.album);
    text(Field::Version, &current.version, &merged.version);
    text(Field::Genre, &current.genre, &merged.genre);
    text(Field::Comment, &current.comment, &merged.comment);
    text(Field::Key, &current.key, &merged.key);
    if current.year.is_none() && merged.year.is_some() {
        out.push(Edit {
            field: Field::Year,
            value: merged.year.map(|y| y.to_string()),
        });
    }
    if current.bpm.is_none() && merged.bpm.is_some() {
        out.push(Edit {
            field: Field::Bpm,
            value: merged.bpm.map(|b| b.to_string()),
        });
    }
    if current.rating == 0 && merged.rating > 0 {
        out.push(Edit {
            field: Field::Rating,
            value: Some(merged.rating.to_string()),
        });
    }
    out
}

/// O que o trabalho de um grupo produziu (calculado em paralelo, registrado em série).
enum Keeper {
    /// MP3 novo, já gravado e conferido.
    New {
        path: PathBuf,
        scanned: Box<djpro_db::library::ScannedTrack>,
    },
    /// MP3 320 que já existia no grupo.
    Existing(TrackId),
}

struct Outcome {
    keeper: Keeper,
}

/// Faz o trabalho pesado de um grupo (sem tocar no banco nem na lixeira).
fn work(
    group: &Group,
    plan: &Plan<'_>,
    tags: &HashMap<TrackId, PendingTags>,
    cache: Option<&Path>,
) -> Result<Outcome, &'static str> {
    // A origem precisa abrir e tocar inteira.
    if !djpro_audio::verify_file(&plan.source.path, false).is_ok_and(|v| v.is_intact()) {
        return Err("source-corrupt");
    }
    // Já existe um MP3 320 íntegro no grupo: ele fica.
    if let Some(r) = plan.reuse
        && djpro_audio::verify_file(&r.path, false).is_ok_and(|v| v.is_intact())
    {
        return Ok(Outcome {
            keeper: Keeper::Existing(r.id),
        });
    }
    let Some(dst) = target_path(&plan.source.path) else {
        return Err("exists");
    };
    djpro_audio::mp3::encode_mp3_320(&plan.source.path, &dst).map_err(|e| {
        tracing::warn!(grupo = %group.key, erro = %e, "falha ao converter");
        "encode-failed"
    })?;
    // O MP3 novo também precisa tocar inteiro antes de qualquer cópia ir para a lixeira.
    let fail = |code: &'static str| {
        let _ = std::fs::remove_file(&dst);
        code
    };
    if !djpro_audio::verify_file(&dst, false).is_ok_and(|v| v.is_intact()) {
        return Err(fail("encode-failed"));
    }
    let ordered: Vec<&PendingTags> = plan
        .meta_order
        .iter()
        .filter_map(|m| tags.get(&m.id))
        .collect();
    let merged = merge_tags(&ordered).ok_or_else(|| fail("encode-failed"))?;
    let write = djpro_tags::TagWrite {
        artwork: cover_for(cache, &merged),
        ..to_write(&merged)
    };
    if let Err(e) = djpro_tags::write_id3v23(&dst, &write) {
        tracing::warn!(grupo = %group.key, erro = %e, "falha ao gravar tags no MP3");
        return Err(fail("encode-failed"));
    }
    let root = PathBuf::from(&plan.source.source);
    let scanned = djpro_scan::scan_file(&root, &dst).ok_or_else(|| fail("encode-failed"))?;
    Ok(Outcome {
        keeper: Keeper::New {
            path: dst,
            scanned: Box::new(scanned),
        },
    })
}

/// Converte em massa os grupos pedidos. Volta na hora; andamento em `duplicates://progress` e fim
/// em `duplicates://done` (ou `duplicates://failed`).
#[tauri::command]
pub(crate) fn duplicates_convert_start(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<Item>,
) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = guard(&state.duplicates);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("duplicatas-converter".into())
        .spawn(move || {
            let result = run(&ws.cache_dir(), &app, &cancel, &items);
            *guard(&app.state::<AppState>().duplicates) = None;
            let emitted = match result {
                Ok(done) => app.emit("duplicates://done", done),
                Err(e) => app.emit("duplicates://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da conversão de duplicatas");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

fn progress(app: &AppHandle, done: u64, total: u64, stage: &str) {
    let _ = app.emit(
        "duplicates://progress",
        JobProgress {
            done,
            total: Some(total),
            stage_key: stage.into(),
        },
    );
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Um lote esperando para entrar no histórico.
#[derive(Default)]
struct Batch {
    created: Vec<Created>,
    edits: Vec<(TrackId, Vec<Edit>)>,
    trashed: Vec<(TrackId, PathBuf)>,
    keep: Option<TrackId>,
    groups: usize,
}

fn flush(conn: &mut rusqlite::Connection, b: &mut Batch) -> IpcResult<()> {
    let b = std::mem::take(b);
    let at = now();
    // Ordem do histórico: MP3 criados, edições de metadados, e por último a lixeira; desfazer
    // (Ctrl+Z) devolve primeiro as cópias e depois remove os MP3.
    conversion::record_created(conn, &b.created, &Origin::User, at)?;
    if !b.edits.is_empty() {
        edit::apply_each(
            conn,
            &b.edits,
            "history-edit",
            &Origin::User,
            Some("duplicates"),
            at,
        )?;
    }
    if let Some(k) = b.keep {
        duplicates::record_trashed(conn, k, &b.trashed, &Origin::User, at)?;
    }
    Ok(())
}

/// Registra o resultado de um grupo: o MP3 novo (ou o que já existia) vira o mantido, ganha os
/// metadados juntados e as outras cópias vão para a lixeira (`trasher`). O lote só entra no
/// histórico em [`flush`].
#[allow(clippy::too_many_arguments)]
fn settle(
    conn: &rusqlite::Connection,
    batch: &mut Batch,
    out: &mut BulkDone,
    group: &Group,
    plan: &Plan<'_>,
    tags: &HashMap<TrackId, PendingTags>,
    keeper: Keeper,
    trasher: &dyn Fn(&Path) -> Result<(), String>,
) -> IpcResult<()> {
    let ordered: Vec<&PendingTags> = plan
        .meta_order
        .iter()
        .filter_map(|m| tags.get(&m.id))
        .collect();
    // Quem fica e quem vai para a lixeira.
    let kept_member = match &keeper {
        Keeper::Existing(id) => Some(*id),
        Keeper::New { .. } => None,
    };
    match keeper {
        Keeper::New { path, scanned } => {
            let source_id: i64 = conn
                .query_row(
                    "SELECT source_id FROM track WHERE id = ?1",
                    [plan.source.id.0],
                    |r| r.get(0),
                )
                .map_err(djpro_db::Error::from)?;
            let donor = plan.meta_order.first().map_or(plan.source.id, |m| m.id);
            batch.created.push(Created {
                original: plan.source.id,
                meta_from: donor,
                fill_from: plan.meta_order.iter().skip(1).map(|m| m.id).collect(),
                source_id,
                scanned: *scanned,
                path,
            });
            out.converted += 1;
        }
        Keeper::Existing(id) => {
            // O MP3 320 existente fica como está; só ganha o que lhe faltava no banco (o arquivo
            // recebe depois, pela gravação de tags).
            if let (Some(cur), Some(merged)) = (tags.get(&id), merge_tags(&ordered)) {
                let edits = gap_edits(cur, &merged);
                if !edits.is_empty() {
                    batch.edits.push((id, edits));
                }
            }
        }
    }
    let mut moved = 0;
    for m in group.members.iter().filter(|m| Some(m.id) != kept_member) {
        match trasher(&m.path) {
            Ok(()) => {
                batch.trashed.push((m.id, m.path.clone()));
                out.bytes_freed += m.file_size;
                out.trashed += 1;
                moved += 1;
            }
            Err(e) => {
                tracing::warn!(faixa = m.id.0, erro = %e, "não foi possível mandar para a lixeira");
                out.failed.push(Failure::new(m.id, "trash-failed"));
            }
        }
    }
    if moved > 0 {
        out.resolved += 1;
        batch.groups += 1;
        batch
            .keep
            .get_or_insert(kept_member.unwrap_or(plan.source.id));
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn run(
    cache_dir: &Path,
    app: &AppHandle,
    cancel: &CancelToken,
    items: &[Item],
) -> IpcResult<BulkDone> {
    let mut conn = djpro_db::open(cache_dir)?;
    progress(app, 0, 0, "dup-bulk-search");
    let groups = duplicates::find_groups(&conn, &crate::duplicates::SIMILAR)?;
    let by_key: HashMap<&str, &Group> = groups.iter().map(|g| (g.key.as_str(), g)).collect();
    let mut jobs: Vec<(&Group, Plan<'_>)> = items
        .iter()
        .filter_map(|it| {
            let g = by_key.get(it.key.as_str())?;
            plan(g, it.source).map(|p| (*g, p))
        })
        .collect();
    // Leitura em ordem de caminho e em paralelo conforme o disco (spec §13.5): 1 por vez em
    // HD/pendrive, mais em SSD.
    jobs.sort_by(|a, b| a.1.source.path.cmp(&b.1.source.path));
    let mut probe: Vec<(TrackId, PathBuf)> = jobs
        .iter()
        .map(|(_, p)| (p.source.id, p.source.path.clone()))
        .collect();
    let parallel = file_pipeline::plan(&mut probe).readers.max(1);
    tracing::info!(
        grupos = jobs.len(),
        paralelo = parallel,
        "convertendo duplicatas"
    );

    let ids: Vec<TrackId> = jobs
        .iter()
        .flat_map(|(g, _)| g.members.iter().map(|m| m.id))
        .collect();
    let tags: HashMap<TrackId, PendingTags> = writeback::tags_for(&conn, &ids)?
        .into_iter()
        .map(|t| (t.id, t))
        .collect();
    let total = jobs.len() as u64;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(parallel)
        .thread_name(|i| format!("dup-converter-{i}"))
        .build()
        .map_err(|e| IpcError::internal(&e.to_string()))?;

    let mut out = BulkDone {
        groups: total,
        resolved: 0,
        trashed: 0,
        bytes_freed: 0,
        converted: 0,
        skipped: Vec::new(),
        failed: Vec::new(),
        canceled: false,
        can_undo: false,
        can_redo: false,
    };
    let mut batch = Batch::default();
    let (tx, rx) = std::sync::mpsc::channel();
    let tags = &tags;
    let cache = Some(cache_dir);
    let jobs_ref = &jobs;
    std::thread::scope(|scope| -> IpcResult<()> {
        scope.spawn(move || {
            pool.install(|| {
                jobs_ref
                    .par_iter()
                    .enumerate()
                    .for_each_with(tx, |tx, (i, (g, p))| {
                        if cancel.is_canceled() {
                            return;
                        }
                        let _ = tx.send((i, work(g, p, tags, cache)));
                    });
            });
        });
        let mut seen = 0_u64;
        for (i, result) in rx {
            seen += 1;
            progress(app, seen, total, "dup-convert-apply");
            let (group, plan) = &jobs[i];
            let keeper = match result {
                Ok(o) => o.keeper,
                Err(code) => {
                    out.skipped.push(SkippedGroup {
                        key: group.key.clone(),
                        reason: code,
                    });
                    continue;
                }
            };
            settle(
                &conn,
                &mut batch,
                &mut out,
                group,
                plan,
                tags,
                keeper,
                &|p| trash::delete(p).map_err(|e| e.to_string()),
            )?;
            if batch.groups >= BATCH_GROUPS {
                flush(&mut conn, &mut batch)?;
            }
        }
        Ok(())
    })?;
    flush(&mut conn, &mut batch)?;
    out.canceled = cancel.is_canceled();
    (out.can_undo, out.can_redo) = edit::can_undo_redo(&conn)?;
    Ok(out)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::too_many_lines
)]
mod tests {
    use super::*;

    fn member(id: i64, format: &str, bitrate: Option<u32>, filled: u8) -> Member {
        let mut m = Member::for_test(id, false);
        m.format = format.into();
        m.bitrate = bitrate;
        m.filled = filled;
        m
    }

    fn group(members: Vec<Member>) -> Group {
        Group {
            key: "k".into(),
            level: duplicates::Level::SameSong,
            recoverable_bytes: 0,
            convertible: true,
            members,
        }
    }

    fn tags(id: i64, title: Option<&str>, genre: Option<&str>, rating: u8) -> PendingTags {
        PendingTags {
            id: TrackId(id),
            path: PathBuf::from("/x"),
            title: title.map(Into::into),
            artist: None,
            album: None,
            version: None,
            genre: genre.map(Into::into),
            comment: None,
            year: None,
            bpm: None,
            key: None,
            rating,
            artwork_edited: false,
            artwork: None,
        }
    }

    #[test]
    fn source_is_the_best_quality_file_and_the_dj_choice_wins() {
        let g = group(vec![
            member(1, "mp3", Some(192), 7),
            member(2, "wav", None, 1),
            member(3, "flac", None, 3),
        ]);
        // Entre os sem perdas, o maior arquivo (WAV vs FLAC do mesmo áudio, sem tamanho distinto
        // aqui: desempata pelo menor id).
        assert_eq!(plan(&g, None).unwrap().source.id.0, 2);
        assert_eq!(plan(&g, Some(TrackId(1))).unwrap().source.id.0, 1);
        // Escolha fora do grupo é ignorada.
        assert_eq!(plan(&g, Some(TrackId(99))).unwrap().source.id.0, 2);
    }

    #[test]
    fn an_existing_mp3_320_is_reused_and_metadata_comes_from_who_has_more() {
        let g = group(vec![
            member(1, "mp3", Some(320), 2),
            member(2, "wav", None, 6),
            member(3, "mp3", Some(192), 4),
        ]);
        let p = plan(&g, None).unwrap();
        assert_eq!(p.reuse.unwrap().id.0, 1);
        let order: Vec<i64> = p.meta_order.iter().map(|m| m.id.0).collect();
        assert_eq!(order, [2, 3, 1], "mais metadados primeiro");
        // Um grupo de um só formato não é "convertível".
        let mut single = group(vec![
            member(1, "mp3", Some(192), 1),
            member(2, "mp3", Some(128), 1),
        ]);
        single.convertible = false;
        assert!(plan(&single, None).is_none());
    }

    #[test]
    fn target_path_never_overwrites_and_renames_when_the_source_is_already_an_mp3() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        // WAV: o MP3 fica ao lado, com o mesmo nome.
        assert_eq!(target_path(&wav), Some(dir.path().join("a.mp3")));
        // O nome está ocupado: ganha " (320)".
        std::fs::write(dir.path().join("a.mp3"), b"x").unwrap();
        assert_eq!(target_path(&wav), Some(dir.path().join("a (320).mp3")));
        // A origem já é MP3: não pode ser o mesmo arquivo.
        let mp3 = dir.path().join("a.mp3");
        assert_eq!(target_path(&mp3), Some(dir.path().join("a (320).mp3")));
        std::fs::write(dir.path().join("a (320).mp3"), b"x").unwrap();
        assert_eq!(target_path(&mp3), Some(dir.path().join("a (320) 2.mp3")));
    }

    #[test]
    fn merge_takes_the_richest_and_fills_only_the_gaps() {
        let rich = tags(2, Some("Titulo"), None, 0);
        let other = tags(1, Some("Outro titulo"), Some("House"), 4);
        let m = merge_tags(&[&rich, &other]).unwrap();
        assert_eq!(
            m.title.as_deref(),
            Some("Titulo"),
            "o que tem valor não muda"
        );
        assert_eq!(
            m.genre.as_deref(),
            Some("House"),
            "o que faltava vem da outra"
        );
        assert_eq!(m.rating, 4);
        // Edições para o MP3 que já existia: só os campos vazios.
        let cur = tags(1, None, None, 0);
        let edits = gap_edits(&cur, &m);
        let fields: Vec<Field> = edits.iter().map(|e| e.field).collect();
        assert_eq!(fields, [Field::Title, Field::Genre, Field::Rating]);
        assert_eq!(gap_edits(&m, &m), vec![]);
    }

    /// WAV mono de 4 s.
    fn write_wav(path: &Path, hz: f32) {
        let rate = 22_050_u32;
        let mut data = Vec::new();
        for i in 0..rate * 4 {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let v = ((std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * 0.5 * 32767.0)
                as i16;
            data.extend_from_slice(&v.to_le_bytes());
        }
        let n = data.len() as u32;
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + n).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&n.to_le_bytes());
        w.extend_from_slice(&data);
        std::fs::write(path, w).unwrap();
    }

    #[test]
    fn end_to_end_converts_merges_metadata_and_trashes_the_rest() {
        use djpro_db::{
            edit::{Edit, Field, apply},
            library::{ensure_source, upsert_scanned},
        };
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("musicas");
        std::fs::create_dir_all(&root).unwrap();
        let (wav, other) = (root.join("a.wav"), root.join("b.wav"));
        write_wav(&wav, 330.0);
        write_wav(&other, 330.0);
        let mut conn = djpro_db::open(dir.path()).unwrap();
        let src = ensure_source(&conn, &root.to_string_lossy(), 0).unwrap();
        let scanned: Vec<_> = [&wav, &other]
            .iter()
            .map(|p| djpro_scan::scan_file(&root, p).unwrap())
            .collect();
        let tx = conn.transaction().unwrap();
        upsert_scanned(&tx, src, &scanned, 1).unwrap();
        tx.commit().unwrap();
        let id_of = |c: &rusqlite::Connection, rel: &str| -> i64 {
            c.query_row("SELECT id FROM track WHERE rel_path = ?1", [rel], |r| {
                r.get(0)
            })
            .unwrap()
        };
        let (a, b) = (id_of(&conn, "a.wav"), id_of(&conn, "b.wav"));
        // `b` tem mais metadados que `a` (a origem de áudio).
        apply(
            &mut conn,
            &[TrackId(b)],
            &[
                Edit {
                    field: Field::Title,
                    value: Some("Meu Titulo".into()),
                },
                Edit {
                    field: Field::Artist,
                    value: Some("Artista".into()),
                },
                Edit {
                    field: Field::Genre,
                    value: Some("House".into()),
                },
            ],
            &Origin::User,
            None,
            2,
        )
        .unwrap();
        apply(
            &mut conn,
            &[TrackId(a)],
            &[Edit {
                field: Field::Rating,
                value: Some("4".into()),
            }],
            &Origin::User,
            None,
            3,
        )
        .unwrap();

        let mut ma = Member::for_test(a, false);
        ma.path = wav.clone();
        ma.source = root.to_string_lossy().into();
        ma.filled = 1;
        let mut mb = Member::for_test(b, false);
        mb.path = other.clone();
        mb.source = root.to_string_lossy().into();
        mb.format = "flac".into(); // formatos diferentes: a cópia "b" faz de FLAC
        mb.filled = 3;
        mb.file_size = 5;
        ma.format = "wav".into();
        ma.file_size = 10;
        let g = group(vec![ma, mb]);
        let p = plan(&g, None).unwrap();
        assert_eq!(p.source.id.0, a, "WAV vence FLAC (maior)");
        let tags: HashMap<TrackId, PendingTags> =
            writeback::tags_for(&conn, &[TrackId(a), TrackId(b)])
                .unwrap()
                .into_iter()
                .map(|t| (t.id, t))
                .collect();

        let outcome = work(&g, &p, &tags, Some(dir.path())).unwrap();
        let mp3 = root.join("a.mp3");
        assert!(mp3.exists());
        let mut batch = Batch::default();
        let mut out = BulkDone {
            groups: 1,
            resolved: 0,
            trashed: 0,
            converted: 0,
            bytes_freed: 0,
            skipped: vec![],
            failed: vec![],
            canceled: false,
            can_undo: false,
            can_redo: false,
        };
        // "Lixeira" de mentira: só remove.
        settle(
            &conn,
            &mut batch,
            &mut out,
            &g,
            &p,
            &tags,
            outcome.keeper,
            &|p| std::fs::remove_file(p).map_err(|e| e.to_string()),
        )
        .unwrap();
        flush(&mut conn, &mut batch).unwrap();

        assert_eq!((out.converted, out.trashed, out.resolved), (1, 2, 1));
        assert!(!wav.exists() && !other.exists(), "as cópias saíram");
        // O MP3 novo está na biblioteca com os metadados juntados (base: quem tem mais).
        let (title, genre, rating, derived): (Option<String>, Option<i64>, u8, Option<i64>) = conn
            .query_row(
                "SELECT title, genre_id, rating, derived_from FROM track WHERE rel_path = 'a.mp3'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(title.as_deref(), Some("Meu Titulo"));
        assert!(genre.is_some());
        assert_eq!(rating, 4, "a nota que só existia na outra cópia veio junto");
        assert_eq!(derived, Some(a));
        // E as cópias estão como ausentes (foram para a lixeira), com ação no histórico.
        let missing: i64 = conn
            .query_row(
                "SELECT count(*) FROM track WHERE status = 'missing'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(missing, 2);
        // As tags também foram gravadas no arquivo.
        let tag = lofty_title(&mp3);
        assert_eq!(tag.as_deref(), Some("Meu Titulo"));
    }

    #[test]
    fn an_mp3_source_is_reencoded_to_a_new_name_without_touching_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("t.wav");
        write_wav(&wav, 440.0);
        let mp3 = dir.path().join("t.mp3");
        djpro_audio::mp3::encode_mp3_320(&wav, &mp3).unwrap();
        let mut m = Member::for_test(1, false);
        m.path = mp3.clone();
        m.source = dir.path().to_string_lossy().into();
        m.format = "mp3".into();
        m.bitrate = Some(192);
        let g = group(vec![m, member(2, "mp3", Some(128), 0)]);
        let p = plan(&g, None).unwrap();
        assert_eq!(p.source.id.0, 1);
        let mut tg = HashMap::new();
        tg.insert(TrackId(1), tags(1, Some("Titulo"), None, 0));
        tg.insert(TrackId(2), tags(2, None, Some("House"), 3));
        let out = work(&g, &p, &tg, Some(dir.path())).unwrap();
        assert!(mp3.exists(), "a origem continua até a lixeira");
        match out.keeper {
            Keeper::New { path, .. } => assert_eq!(path, dir.path().join("t (320).mp3")),
            Keeper::Existing(_) => panic!("devia ter criado um MP3 novo"),
        }
    }

    fn lofty_title(p: &Path) -> Option<String> {
        djpro_scan::scan_file(p.parent().unwrap(), p).and_then(|s| s.title)
    }
}
