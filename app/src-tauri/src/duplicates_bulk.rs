//! Resolver duplicatas em massa (spec §7.5, "Resolver em lote").
//!
//! Só entram os grupos em que o **áudio é o mesmo**: "Idêntico" (mesmos bytes) e "Mesmo áudio"
//! (mesmo PCM decodificado, mesmo que o formato, as tags ou a capa mudem). "Mesma música" e
//! "Versão?" nunca são tocados aqui: ficam na triagem manual.
//!
//! Antes de mandar qualquer cópia para a lixeira, o arquivo **mantido** é decodificado por
//! inteiro e precisa estar íntegro (sem pacote ruim nem truncamento), e cada cópia é
//! reconferida contra ele (hash dos bytes ou hash do áudio). O que não passa fica de fora, no
//! grupo, para o DJ decidir.
//!
//! Leitura do disco como nos outros processos pesados (spec §13.5): um arquivo por vez em
//! HD/pendrive, na ordem do caminho, lido inteiro para a memória, uma vez só para hash e
//! decodificação, e o cálculo em paralelo. A lixeira e o registro no histórico vêm depois,
//! em lotes de [`BATCH_GROUPS`] grupos (cada lote é uma ação do Ctrl+Z).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use djpro_audio::Verified;
use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    duplicates::{self, Group, Level, Member},
    edit,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    duplicates::Failure,
    error::{IpcError, IpcResult},
    file_pipeline::{self, Loaded},
    state::{AppState, guard},
};

/// Quantos grupos entram numa ação do histórico (um Ctrl+Z desfaz o lote inteiro).
const BATCH_GROUPS: usize = 50;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SkippedGroup {
    pub(crate) key: String,
    /// `keep-corrupt` (o arquivo a manter não passou na checagem) ou `nothing-to-trash` (nenhuma
    /// cópia confirmou ser igual).
    pub(crate) reason: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct BulkDone {
    /// Grupos elegíveis (idêntico e mesmo áudio) no início.
    pub(crate) groups: u64,
    /// Grupos resolvidos (ao menos uma cópia foi para a lixeira).
    pub(crate) resolved: u64,
    pub(crate) trashed: u64,
    /// MP3 320 criados (só na conversão de duplicatas).
    pub(crate) converted: u64,
    pub(crate) bytes_freed: i64,
    pub(crate) skipped: Vec<SkippedGroup>,
    pub(crate) failed: Vec<Failure>,
    pub(crate) canceled: bool,
    pub(crate) can_undo: bool,
    pub(crate) can_redo: bool,
}

/// O que conferir de cada arquivo, numa única leitura.
#[derive(Debug, Clone, Copy, Default)]
struct Need {
    /// Hash de todos os bytes.
    file_hash: bool,
    /// Decodificar por inteiro e checar a integridade.
    decode: bool,
    /// Calcular junto o hash do áudio.
    audio_hash: bool,
}

/// Resultado da conferência de um arquivo.
#[derive(Debug, Default)]
struct Check {
    file_hash: Option<String>,
    /// `None` = não foi pedido; `Err` = não decodificou.
    verified: Option<Result<Verified, String>>,
    /// Erro de leitura do disco.
    io_error: Option<String>,
}

fn check_file(job: Loaded, need: Need) -> Check {
    let ext = job
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_owned);
    match job.data {
        Ok(Some(bytes)) => Check {
            file_hash: need.file_hash.then(|| djpro_scan::hash_bytes(&bytes)),
            verified: need.decode.then(|| {
                djpro_audio::verify_bytes(bytes, ext.as_deref(), need.audio_hash)
                    .map_err(|e| e.to_string())
            }),
            io_error: None,
        },
        // Grande demais para a memória: lê do disco (duas passadas, só neste caso raro).
        Ok(None) => {
            let (hash, io_error) = if need.file_hash {
                match djpro_scan::full_hash(&job.path) {
                    Ok(h) => (Some(h), None),
                    Err(e) => (None, Some(e.to_string())),
                }
            } else {
                (None, None)
            };
            Check {
                file_hash: hash,
                verified: need.decode.then(|| {
                    djpro_audio::verify_file(&job.path, need.audio_hash).map_err(|e| e.to_string())
                }),
                io_error,
            }
        }
        Err(e) => Check {
            io_error: Some(e.to_string()),
            ..Check::default()
        },
    }
}

/// Atualiza o hash guardado das faixas cujo arquivo lido não bate com ele e marca como ausentes
/// as que não existem mais.
fn heal(
    conn: &mut rusqlite::Connection,
    groups: &[djpro_db::duplicates::Group],
    checks: &HashMap<TrackId, Check>,
) -> IpcResult<()> {
    let mut gone: Vec<TrackId> = Vec::new();
    for m in groups.iter().flat_map(|g| g.members.iter()) {
        let Some(c) = checks.get(&m.id) else { continue };
        match &c.file_hash {
            Some(h) if m.file_hash.as_ref() != Some(h) => {
                duplicates::store_file_hash(conn, m.id, h, now())?;
            }
            None if c.io_error.is_some() && !m.path.exists() => gone.push(m.id),
            _ => {}
        }
    }
    if !gone.is_empty() {
        gone.sort();
        gone.dedup();
        let tx = conn.transaction().map_err(djpro_db::Error::from)?;
        djpro_db::library::mark_missing(&tx, &gone, now())?;
        tx.commit().map_err(djpro_db::Error::from)?;
    }
    Ok(())
}

/// Qual manter: a faixa que o DJ marcou, se ela é do grupo; senão a sugestão da regra.
fn keeper<'a>(group: &'a Group, prefer: &HashSet<TrackId>) -> Option<&'a Member> {
    group
        .members
        .iter()
        .find(|m| prefer.contains(&m.id))
        .or_else(|| group.members.iter().find(|m| m.keep))
        .or_else(|| group.members.first())
}

/// O que conferir de cada arquivo de `groups`, somando as necessidades de quem aparece em mais
/// de um grupo.
fn needs(groups: &[Group], prefer: &HashSet<TrackId>) -> HashMap<TrackId, Need> {
    let mut out: HashMap<TrackId, Need> = HashMap::new();
    for g in groups {
        let Some(keep) = keeper(g, prefer) else {
            continue;
        };
        for m in &g.members {
            let n = out.entry(m.id).or_default();
            if g.level == Level::Identical {
                n.file_hash = true;
                // Só o mantido precisa estar íntegro.
                n.decode |= m.id == keep.id;
            } else {
                n.decode = true;
                n.audio_hash = true;
            }
        }
    }
    out
}

/// Por que um grupo não foi resolvido.
#[derive(Debug, PartialEq, Eq)]
enum Skip {
    KeepCorrupt,
    NothingToTrash,
}

/// Decide, com as conferências feitas, quais cópias de `group` vão para a lixeira.
///
/// O arquivo mantido precisa ter sido lido e decodificado sem problema. Cada cópia só entra se
/// o conteúdo recém-conferido bate com o do mantido (hash dos bytes nas idênticas, hash do áudio
/// nas de mesmo áudio); a que mudou ou não pôde ser lida vai em `failed` e fica onde está.
fn decide<'a>(
    group: &'a Group,
    keep: &Member,
    checks: &HashMap<TrackId, Check>,
    failed: &mut Vec<Failure>,
) -> Result<Vec<&'a Member>, Skip> {
    let intact =
        |c: &Check| c.io_error.is_none() && matches!(&c.verified, Some(Ok(v)) if v.is_intact());
    let kept = checks
        .get(&keep.id)
        .filter(|c| intact(c))
        .ok_or(Skip::KeepCorrupt)?;
    // A identidade que as cópias precisam ter.
    let audio = |c: &Check| match &c.verified {
        Some(Ok(v)) => v.audio_hash.clone(),
        _ => None,
    };
    let same = |c: &Check| {
        if group.level == Level::Identical {
            c.file_hash.is_some() && c.file_hash == kept.file_hash
        } else {
            audio(c).is_some() && audio(c) == audio(kept)
        }
    };
    if group.level == Level::Identical && kept.file_hash.is_none() {
        return Err(Skip::KeepCorrupt);
    }
    if group.level != Level::Identical && !same(kept) {
        // Sem hash do áudio do mantido (faixa curta demais): não há como confirmar.
        return Err(Skip::KeepCorrupt);
    }

    let mut trash = Vec::new();
    for m in group.members.iter().filter(|m| m.id != keep.id) {
        match checks.get(&m.id) {
            Some(c) if c.io_error.is_some() => failed.push(Failure::new(m.id, "io")),
            Some(c) if same(c) => trash.push(m),
            _ => failed.push(Failure::new(m.id, "changed")),
        }
    }
    if trash.is_empty() {
        return Err(Skip::NothingToTrash);
    }
    Ok(trash)
}

/// Resolve em massa os grupos de áudio igual. Volta na hora; o andamento chega por eventos
/// (`duplicates://progress`, `duplicates://done`, `duplicates://failed`).
///
/// `prefer` traz as faixas que o DJ marcou para manter nos grupos da tela: em cada grupo
/// automático, a marcada (se houver) é a mantida; senão vale a regra (mais metadados primeiro).
#[tauri::command]
pub(crate) fn duplicates_apply_auto(
    app: AppHandle,
    state: State<'_, AppState>,
    prefer: Vec<TrackId>,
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
        .name("duplicatas-em-massa".into())
        .spawn(move || {
            let result = run(
                &ws.cache_dir(),
                &app,
                &cancel,
                &prefer.into_iter().collect(),
            );
            *guard(&app.state::<AppState>().duplicates) = None;
            let emitted = match result {
                Ok(done) => app.emit("duplicates://done", done),
                Err(e) => app.emit("duplicates://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim das duplicatas em massa");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn duplicates_apply_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.duplicates).as_ref() {
        t.cancel();
    }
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

#[allow(clippy::too_many_lines)]
fn run(
    cache_dir: &std::path::Path,
    app: &AppHandle,
    cancel: &CancelToken,
    prefer: &HashSet<TrackId>,
) -> IpcResult<BulkDone> {
    let mut conn = djpro_db::open(cache_dir)?;

    progress(app, 0, 0, "dup-bulk-search");
    duplicates::ensure_file_hashes(&conn, now(), &djpro_scan::full_hash)?;
    let groups = duplicates::find_auto_groups(&conn)?;
    let total_groups = groups.len() as u64;

    // 1. Conferir os arquivos (leitura sequencial, uma vez só).
    let need = needs(&groups, prefer);
    let mut items: Vec<(TrackId, PathBuf)> = groups
        .iter()
        .flat_map(|g| g.members.iter())
        .filter(|m| need.contains_key(&m.id))
        .map(|m| (m.id, m.path.clone()))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let plan = file_pipeline::plan(&mut items);
    tracing::info!(
        grupos = total_groups,
        arquivos = items.len(),
        workers = plan.workers,
        leitores = plan.readers,
        ssd = plan.ssd,
        "duplicatas em massa: conferindo"
    );
    let total_files = items.len() as u64;
    let mut checks: HashMap<TrackId, Check> = HashMap::with_capacity(items.len());
    file_pipeline::run(
        &items,
        cancel,
        plan.workers,
        plan.readers,
        "duplicatas",
        |job| {
            let n = need.get(&job.id).copied().unwrap_or_default();
            check_file(job, n)
        },
        |id, c| {
            checks.insert(id, c);
            let seen = checks.len() as u64;
            if seen.is_multiple_of(3) || seen == total_files {
                progress(app, seen, total_files, "dup-bulk-verify");
            }
            Ok(())
        },
    )?;

    // Cura o banco com o que foi lido: hash guardado velho (o arquivo mudou) e arquivo que não
    // existe mais. Sem isso o grupo ficaria preso, voltando a falhar a cada "Aplicar todas".
    heal(&mut conn, &groups, &checks)?;

    // 2. Lixeira e histórico, grupo a grupo, em lotes.
    let mut out = BulkDone {
        groups: total_groups,
        resolved: 0,
        trashed: 0,
        converted: 0,
        bytes_freed: 0,
        skipped: Vec::new(),
        failed: Vec::new(),
        canceled: cancel.is_canceled(),
        can_undo: false,
        can_redo: false,
    };
    let mut batch: Vec<(TrackId, PathBuf)> = Vec::new();
    let mut batch_keep: Option<TrackId> = None;
    let mut in_batch = 0_usize;
    let flush = |conn: &mut rusqlite::Connection,
                 batch: &mut Vec<(TrackId, PathBuf)>,
                 keep: &mut Option<TrackId>|
     -> IpcResult<()> {
        if let Some(k) = keep.take() {
            duplicates::record_trashed(conn, k, batch, &Origin::User, now())?;
        }
        batch.clear();
        Ok(())
    };

    for (i, g) in groups.iter().enumerate() {
        if out.canceled || cancel.is_canceled() {
            out.canceled = true;
            break;
        }
        progress(app, i as u64, total_groups, "dup-bulk-apply");
        let Some(keep) = keeper(g, prefer) else {
            continue;
        };
        let trash = match decide(g, keep, &checks, &mut out.failed) {
            Ok(t) => t,
            Err(reason) => {
                out.skipped.push(SkippedGroup {
                    key: g.key.clone(),
                    reason: match reason {
                        Skip::KeepCorrupt => "keep-corrupt",
                        Skip::NothingToTrash => "nothing-to-trash",
                    },
                });
                continue;
            }
        };
        let mut moved = 0;
        for m in trash {
            match trash::delete(&m.path) {
                Ok(()) => {
                    batch.push((m.id, m.path.clone()));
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
            in_batch += 1;
            batch_keep.get_or_insert(keep.id);
        }
        if in_batch >= BATCH_GROUPS {
            flush(&mut conn, &mut batch, &mut batch_keep)?;
            in_batch = 0;
        }
    }
    flush(&mut conn, &mut batch, &mut batch_keep)?;
    progress(app, total_groups, total_groups, "dup-bulk-apply");
    (out.can_undo, out.can_redo) = edit::can_undo_redo(&conn)?;
    Ok(out)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::cast_possible_truncation
)]
mod tests {
    use super::*;

    fn member(id: i64, keep: bool) -> Member {
        duplicates::Member::for_test(id, keep)
    }

    fn group(level: Level, members: Vec<Member>) -> Group {
        Group {
            key: format!("k{}", members.len()),
            level,
            recoverable_bytes: 0,
            convertible: false,
            members,
        }
    }

    fn ok(hash: &str, audio: Option<&str>, problems: u64) -> Check {
        Check {
            file_hash: Some(hash.into()),
            verified: Some(Ok(Verified {
                audio_hash: audio.map(Into::into),
                problems,
            })),
            io_error: None,
        }
    }

    #[test]
    fn identical_trashes_copies_with_the_same_bytes_and_keeps_changed_ones() {
        let g = group(
            Level::Identical,
            vec![member(1, true), member(2, false), member(3, false)],
        );
        let mut checks = HashMap::new();
        checks.insert(TrackId(1), ok("A", None, 0));
        checks.insert(TrackId(2), ok("A", None, 0));
        checks.insert(
            TrackId(3),
            Check {
                file_hash: Some("B".into()),
                ..Check::default()
            },
        );
        let mut failed = Vec::new();
        let t = decide(&g, &g.members[0], &checks, &mut failed).unwrap();
        assert_eq!(t.iter().map(|m| m.id.0).collect::<Vec<_>>(), [2]);
        assert_eq!(failed.len(), 1, "a cópia que mudou fica");
    }

    #[test]
    fn a_corrupt_or_truncated_keeper_skips_the_whole_group() {
        let g = group(Level::Identical, vec![member(1, true), member(2, false)]);
        let mut checks = HashMap::new();
        checks.insert(TrackId(1), ok("A", None, 1));
        checks.insert(TrackId(2), ok("A", None, 0));
        let mut failed = Vec::new();
        assert_eq!(
            decide(&g, &g.members[0], &checks, &mut failed).err(),
            Some(Skip::KeepCorrupt)
        );
        // Nem lido: também não apaga nada.
        checks.insert(
            TrackId(1),
            Check {
                io_error: Some("x".into()),
                ..Check::default()
            },
        );
        assert_eq!(
            decide(&g, &g.members[0], &checks, &mut failed).err(),
            Some(Skip::KeepCorrupt)
        );
    }

    #[test]
    fn same_audio_compares_the_decoded_audio_across_formats() {
        let g = group(
            Level::SameAudio,
            vec![member(1, true), member(2, false), member(3, false)],
        );
        let mut checks = HashMap::new();
        checks.insert(TrackId(1), ok("W", Some("PCM"), 0)); // WAV
        checks.insert(TrackId(2), ok("F", Some("PCM"), 0)); // FLAC, mesmo áudio
        checks.insert(TrackId(3), ok("X", Some("OUTRO"), 0)); // áudio diferente
        let mut failed = Vec::new();
        let t = decide(&g, &g.members[0], &checks, &mut failed).unwrap();
        assert_eq!(t.iter().map(|m| m.id.0).collect::<Vec<_>>(), [2]);
        assert_eq!(failed.len(), 1);
    }

    /// WAV mono de 4 s; `tag` acrescenta um bloco `LIST` (muda os bytes, não o áudio).
    fn write_wav(path: &std::path::Path, seed: f32, tag: bool, cut: bool) {
        let rate = 22_050_u32;
        let mut data = Vec::new();
        for i in 0..rate * 4 {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let v = ((std::f32::consts::TAU * (220.0 + seed) * i as f32 / rate as f32).sin()
                * 0.5
                * 32767.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
        }
        let extra: &[u8] = if tag {
            b"LIST\x04\x00\x00\x00abcd"
        } else {
            b""
        };
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32 + extra.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(extra);
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        if cut {
            w.truncate(w.len() * 6 / 10);
        }
        std::fs::write(path, w).unwrap();
    }

    fn real_checks(files: &[(i64, &std::path::Path)], need: Need) -> HashMap<TrackId, Check> {
        files
            .iter()
            .map(|(id, p)| {
                (
                    TrackId(*id),
                    check_file(file_pipeline::load(TrackId(*id), p), need),
                )
            })
            .collect()
    }

    fn group_of(level: Level, dir: &std::path::Path, ids: &[i64]) -> Group {
        let mut members: Vec<Member> = ids.iter().map(|&i| member(i, i == ids[0])).collect();
        for m in &mut members {
            m.path = dir.join(format!("{}.wav", m.id.0));
        }
        group(level, members)
    }

    #[test]
    fn real_files_identical_copies_pass_and_a_cut_keeper_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            dir.path().join("1.wav"),
            dir.path().join("2.wav"),
            dir.path().join("3.wav"),
        );
        write_wav(&a, 0.0, false, false);
        std::fs::copy(&a, &b).unwrap();
        write_wav(&c, 0.0, false, true); // truncado
        let need = Need {
            file_hash: true,
            decode: true,
            audio_hash: false,
        };
        let checks = real_checks(&[(1, &a), (2, &b), (3, &c)], need);

        let g = group_of(Level::Identical, dir.path(), &[1, 2]);
        let mut failed = Vec::new();
        let t = decide(&g, &g.members[0], &checks, &mut failed).unwrap();
        assert_eq!(t.iter().map(|m| m.id.0).collect::<Vec<_>>(), [2]);

        // Se o "mantido" é o arquivo cortado, nada é apagado.
        let g = group_of(Level::Identical, dir.path(), &[3, 1]);
        assert_eq!(
            decide(&g, &g.members[0], &checks, &mut failed).err(),
            Some(Skip::KeepCorrupt)
        );
    }

    #[test]
    fn real_files_same_audio_with_different_bytes_and_a_different_recording() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            dir.path().join("1.wav"),
            dir.path().join("2.wav"),
            dir.path().join("3.wav"),
        );
        write_wav(&a, 0.0, true, false); // com bloco de tags
        write_wav(&b, 0.0, false, false); // mesmo áudio, bytes diferentes
        write_wav(&c, 40.0, false, false); // outra gravação
        let need = Need {
            file_hash: false,
            decode: true,
            audio_hash: true,
        };
        let checks = real_checks(&[(1, &a), (2, &b), (3, &c)], need);
        let g = group_of(Level::SameAudio, dir.path(), &[1, 2, 3]);
        let mut failed = Vec::new();
        let t = decide(&g, &g.members[0], &checks, &mut failed).unwrap();
        assert_eq!(
            t.iter().map(|m| m.id.0).collect::<Vec<_>>(),
            [2],
            "só a de áudio igual"
        );
        assert_eq!(failed.len(), 1, "a outra gravação fica para a triagem");
    }

    #[test]
    fn the_dj_choice_wins_over_the_suggestion() {
        let g = group(Level::Identical, vec![member(1, true), member(2, false)]);
        let mut prefer = HashSet::new();
        prefer.insert(TrackId(2));
        assert_eq!(keeper(&g, &prefer).unwrap().id, TrackId(2));
        assert_eq!(keeper(&g, &HashSet::new()).unwrap().id, TrackId(1));
        // Marca de uma faixa que não é do grupo é ignorada.
        let other: HashSet<_> = [TrackId(99)].into();
        assert_eq!(keeper(&g, &other).unwrap().id, TrackId(1));
    }
}
