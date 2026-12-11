//! Assistente "Consolidar projeto" (spec §7.9): junta as músicas de todas as pastas da
//! biblioteca (HD, SSD, pendrive) num destino só, copia os arquivos e religa as faixas.
//!
//! O planejamento e o registro ficam em `djpro_db::consolidate`; aqui ficam a prévia (espaço,
//! discos, ausentes), a cópia e a ligação com a UI. Não destrutivo: os originais nunca são
//! tocados, nada é sobrescrito e a ação inteira se desfaz com Ctrl+Z (as faixas voltam aos
//! caminhos anteriores).
//!
//! Desempenho (spec §13.5): a cópia lê um arquivo por vez, em ordem de pasta e de caminho,
//! enquanto qualquer disco envolvido for HD/USB ou de tipo desconhecido; só quando origem e
//! destino são SSD usa até 4 cópias ao mesmo tempo. Memória constante: o arquivo é copiado em
//! fluxo, nunca inteiro para a RAM.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};

use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::consolidate::{self, Destination, Entry, Layout, Moved, Plan, Step};
use djpro_pendrive_guard::durable;
use serde::Serialize;
use sysinfo::Disks;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::{WorkspaceDto, lock},
    error::{IpcError, IpcResult},
    state::{AppState, guard},
    workers::{self, DiskClass},
};

/// Folga sobre o tamanho das faixas: o sistema de arquivos gasta um pouco além do conteúdo.
const SPACE_MARGIN: u64 = 64 * 1024 * 1024;
/// Quantas faixas a prévia mostra como exemplo.
const SAMPLES: usize = 8;

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Caminho como o banco guarda: `/` em qualquer sistema.
fn db_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Consultas ao destino no disco e no banco, para o planejamento nunca sobrescrever nada.
struct DiskDest {
    root: PathBuf,
    /// Faixas já registradas no destino (minúsculas).
    in_db: HashSet<String>,
}

impl Destination for DiskDest {
    fn occupied(&self, rel: &str) -> bool {
        self.in_db.contains(&rel.to_lowercase()) || self.root.join(rel).symlink_metadata().is_ok()
    }

    fn is_same_file(&self, rel: &str, entry: &Entry) -> bool {
        let path = self.root.join(rel);
        let same_size =
            std::fs::metadata(&path).is_ok_and(|m| i64::try_from(m.len()).ok() == Some(entry.size));
        // Sem o hash da faixa não dá para afirmar que é o mesmo arquivo: não reaproveita.
        same_size
            && entry.quick_hash.is_some()
            && djpro_scan::quick_hash(&path).ok() == entry.quick_hash
    }
}

/// Espaço livre no disco que guarda `path` (ou o ancestral mais próximo que já existe).
fn free_space(path: &Path) -> Option<u64> {
    let mut at = path;
    while !at.exists() {
        at = at.parent()?;
    }
    let at = std::fs::canonicalize(at).ok()?;
    let disks = Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| at.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count())
        .map(sysinfo::Disk::available_space)
}

/// Por que o destino não serve (código estável traduzido na UI).
fn blocked(dest: &Path, roots: &[String]) -> Option<&'static str> {
    if dest.as_os_str().is_empty() {
        return Some("empty");
    }
    if dest.exists() && !dest.is_dir() {
        return Some("not-a-folder");
    }
    let text = db_path(dest);
    // Dentro de uma pasta da biblioteca (e não ela mesma): o próximo escaneamento da pasta de
    // origem traria as cópias de volta como faixas repetidas.
    let inside = roots.iter().any(|r| {
        !r.eq_ignore_ascii_case(text.trim_end_matches('/'))
            && consolidate::relative_under(r, dest).is_some()
    });
    inside.then_some("inside-source")
}

#[derive(Debug, Serialize)]
pub(crate) struct SourceInfo {
    id: i64,
    root: String,
    tracks: usize,
    bytes: i64,
    missing: usize,
    reachable: bool,
    /// `ssd` ou `slow` (HD, USB ou desconhecido).
    disk: &'static str,
}

#[derive(Debug, Serialize)]
pub(crate) struct Sample {
    title: String,
    from: String,
    to: String,
    renamed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct MissingRow {
    id: i64,
    title: String,
    from: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Preview {
    sources: Vec<SourceInfo>,
    /// Faixas que serão copiadas.
    copy: usize,
    /// Já dentro do destino (só religam).
    already: usize,
    /// Cópia idêntica já presente no destino (execução anterior interrompida).
    reuse: usize,
    /// Nomes repetidos que ganharam ` (2)`.
    renamed: usize,
    bytes: i64,
    free: Option<u64>,
    enough_space: bool,
    dest_disk: &'static str,
    /// Origem e destino em SSD: a cópia usa mais de um arquivo por vez.
    parallel: bool,
    missing: Vec<MissingRow>,
    samples: Vec<Sample>,
    /// `empty`, `not-a-folder`, `inside-source` ou `no-tracks`.
    blocked: Option<&'static str>,
}

const fn disk_key(c: DiskClass) -> &'static str {
    match c {
        DiskClass::Ssd => "ssd",
        DiskClass::Slow => "slow",
    }
}

struct Built {
    entries: Vec<Entry>,
    plan: Plan,
    dest: PathBuf,
    dest_text: String,
    block: Option<&'static str>,
}

fn build(state: &AppState, destination: &str, layout: Layout) -> IpcResult<Built> {
    let dest = if destination.trim().is_empty() {
        PathBuf::new()
    } else {
        std::path::absolute(destination).map_err(|e| IpcError::io(&e))?
    };
    let dest_text = db_path(&dest);
    let (entries, in_db) = state.with_db(|c| {
        Ok((
            consolidate::entries(c)?,
            consolidate::taken_at(c, &dest_text)?,
        ))
    })?;
    let roots: Vec<String> = entries
        .iter()
        .map(|e| e.root.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut block = blocked(&dest, &roots);
    if block.is_none() && entries.is_empty() {
        block = Some("no-tracks");
    }
    let plan = if block.is_some() {
        Plan::default()
    } else {
        let at = DiskDest {
            root: dest.clone(),
            in_db,
        };
        consolidate::plan(&entries, &dest_text, layout, &at)
    };
    Ok(Built {
        entries,
        plan,
        dest,
        dest_text,
        block,
    })
}

/// Sem SSD em todos os discos envolvidos, a cópia é de um arquivo por vez.
fn copy_class(entries: &[Entry], dest: &Path) -> DiskClass {
    let roots: BTreeSet<&str> = entries.iter().map(|e| e.root.as_str()).collect();
    let all_ssd = roots
        .iter()
        .all(|r| workers::disk_class(Path::new(r)) == DiskClass::Ssd)
        && workers::disk_class(dest) == DiskClass::Ssd;
    if all_ssd {
        DiskClass::Ssd
    } else {
        DiskClass::Slow
    }
}

/// Cópias ao mesmo tempo: 1 se algum disco é HD/USB/desconhecido, até 4 só em SSD (spec §13.5).
fn readers_for_copy(class: DiskClass) -> usize {
    match class {
        DiskClass::Ssd => workers::readers_for(DiskClass::Ssd, workers::worker_count()),
        DiskClass::Slow => 1,
    }
}

fn title_of(e: &Entry) -> String {
    e.title
        .clone()
        .unwrap_or_else(|| e.rel_path.rsplit('/').next().unwrap_or("").to_owned())
}

/// Prévia: quantas faixas, tamanho, espaço livre, de qual disco vem cada uma. Não altera nada.
#[tauri::command]
pub(crate) async fn consolidate_preview(
    app: AppHandle,
    destination: String,
    layout: Layout,
) -> IpcResult<Preview> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let b = build(&state, &destination, layout)?;

        let mut by_source: BTreeMap<i64, SourceInfo> = BTreeMap::new();
        for e in &b.entries {
            let s = by_source.entry(e.source_id).or_insert_with(|| SourceInfo {
                id: e.source_id,
                root: e.root.clone(),
                tracks: 0,
                bytes: 0,
                missing: 0,
                reachable: Path::new(&e.root).is_dir(),
                disk: disk_key(workers::disk_class(Path::new(&e.root))),
            });
            s.tracks += 1;
            if e.missing {
                s.missing += 1;
            } else {
                s.bytes += e.size;
            }
        }
        let copying: Vec<_> = b
            .plan
            .items
            .iter()
            .filter(|i| i.step == Step::Copy)
            .collect();
        let bytes: i64 = copying.iter().map(|i| i.size).sum();
        let free = (!b.dest.as_os_str().is_empty())
            .then(|| free_space(&b.dest))
            .flatten();
        let enough_space = free.is_none_or(|f| {
            f >= u64::try_from(bytes)
                .unwrap_or(u64::MAX)
                .saturating_add(SPACE_MARGIN)
        });
        let by_id: BTreeMap<TrackId, &Entry> = b.entries.iter().map(|e| (e.id, e)).collect();
        // Os renomeados vêm primeiro: é o que o DJ quer conferir.
        let mut samples: Vec<&consolidate::Planned> =
            b.plan.items.iter().filter(|i| i.renamed).collect();
        samples.extend(b.plan.items.iter().filter(|i| !i.renamed));
        let samples = samples
            .into_iter()
            .take(SAMPLES)
            .filter_map(|i| {
                let e = by_id.get(&i.id)?;
                Some(Sample {
                    title: title_of(e),
                    from: i.src.to_string_lossy().replace('\\', "/"),
                    to: i.to_rel.clone(),
                    renamed: i.renamed,
                })
            })
            .collect();
        let missing = b
            .plan
            .missing
            .iter()
            .filter_map(|id| {
                let e = by_id.get(id)?;
                Some(MissingRow {
                    id: id.0,
                    title: title_of(e),
                    from: e.path().to_string_lossy().replace('\\', "/"),
                })
            })
            .collect();
        Ok(Preview {
            sources: by_source.into_values().collect(),
            copy: copying.len(),
            already: b
                .plan
                .items
                .iter()
                .filter(|i| i.step == Step::AlreadyThere)
                .count(),
            reuse: b
                .plan
                .items
                .iter()
                .filter(|i| i.step == Step::Reuse)
                .count(),
            renamed: b.plan.items.iter().filter(|i| i.renamed).count(),
            bytes,
            free,
            enough_space,
            dest_disk: disk_key(workers::disk_class(&b.dest)),
            parallel: !b.dest.as_os_str().is_empty()
                && copy_class(&b.entries, &b.dest) == DiskClass::Ssd,
            missing,
            samples,
            blocked: b.block,
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Failure {
    id: i64,
    /// `exists` ou um código de erro (`io`, `missing`).
    code: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ConsolidateDone {
    /// Faixas que passaram a apontar para o destino.
    moved: usize,
    copied: usize,
    already: usize,
    reused: usize,
    failed: Vec<Failure>,
    /// Ausentes: continuam onde estavam e seguem na lista de ausentes.
    missing: Vec<MissingRow>,
    /// Pastas de origem que ficaram sem faixas e saíram da biblioteca.
    released: Vec<String>,
    canceled: bool,
    bytes: i64,
    can_undo: bool,
    workspace: Option<WorkspaceDto>,
}

/// Inicia a consolidação. Retorna na hora; andamento em `consolidate://progress`, fim em
/// `consolidate://done` (ou `consolidate://failed`).
#[tauri::command]
pub(crate) fn consolidate_start(
    app: AppHandle,
    state: State<'_, AppState>,
    destination: String,
    layout: Layout,
) -> IpcResult<()> {
    lock(&state).as_ref().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = guard(&state.consolidate);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("consolidate".into())
        .spawn(move || {
            let result = run(&app, &destination, layout, &cancel);
            *guard(&app.state::<AppState>().consolidate) = None;
            let emitted = match result {
                Ok(done) => app.emit("consolidate://done", done),
                Err(e) => app.emit("consolidate://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da consolidação");
            }
        })
        .map_err(|e| IpcError::io(&e))?;
    Ok(())
}

#[tauri::command]
pub(crate) fn consolidate_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.consolidate).as_ref() {
        t.cancel();
    }
}

/// Copia um arquivo para `dst` via temporário, descarregando no dispositivo (gravação segura,
/// como no Pendrive DJPro). Nunca sobrescreve.
fn copy_one(src: &Path, dst: &Path) -> Result<(), &'static str> {
    if dst.symlink_metadata().is_ok() {
        return Err("exists");
    }
    let meta = std::fs::metadata(src).map_err(|_| "missing")?;
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|_| "io")?;
    }
    let tmp = dst.with_file_name(format!(
        ".{}.djpro-tmp",
        dst.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let result = durable::copy_file(src, &tmp)
        .map_err(|e| {
            tracing::warn!(erro = %e, "falha ao copiar");
            "io"
        })
        .and_then(|()| match std::fs::metadata(&tmp) {
            Ok(m) if m.len() == meta.len() => Ok(()),
            _ => Err("io"),
        })
        .and_then(|()| std::fs::rename(&tmp, dst).map_err(|_| "io"));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return result;
    }
    // A cópia mantém a data do original: o próximo escaneamento não a vê como "mudou".
    if let Ok(mtime) = meta.modified() {
        let _ = std::fs::OpenOptions::new()
            .write(true)
            .open(dst)
            .and_then(|f| f.set_modified(mtime));
    }
    Ok(())
}

/// Copia todos os pares `(origem, destino)` com `readers` cópias ao mesmo tempo, na ordem dada
/// (cada trabalhador pega o próximo da fila). `None` = não chegou a rodar (cancelado). No fim,
/// descarrega as pastas criadas no dispositivo. `progress` recebe quantos já terminaram.
fn copy_all(
    pairs: &[(PathBuf, PathBuf)],
    readers: usize,
    cancel: &CancelToken,
    progress: impl Fn(u64) + Sync,
) -> Vec<Option<Result<(), &'static str>>> {
    let next = AtomicUsize::new(0);
    let done = AtomicU64::new(0);
    let outcomes: Mutex<Vec<Option<Result<(), &'static str>>>> =
        Mutex::new(vec![None; pairs.len()]);
    let dirs: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    std::thread::scope(|scope| {
        for _ in 0..readers.max(1) {
            scope.spawn(|| {
                while !cancel.is_canceled() {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some((src, dst)) = pairs.get(n) else {
                        break;
                    };
                    let r = copy_one(src, dst);
                    if r.is_ok()
                        && let Some(dir) = dst.parent()
                    {
                        guard(&dirs).insert(dir.to_path_buf());
                    }
                    guard(&outcomes)[n] = Some(r);
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1);
                }
            });
        }
    });
    // Os nomes das pastas novas também precisam chegar ao dispositivo antes de religar.
    for dir in guard(&dirs).iter() {
        let _ = durable::sync_dir(dir);
    }
    outcomes
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[allow(clippy::too_many_lines)]
fn run(
    app: &AppHandle,
    destination: &str,
    layout: Layout,
    cancel: &CancelToken,
) -> IpcResult<ConsolidateDone> {
    let state = app.state::<AppState>();
    let b = build(&state, destination, layout)?;
    if let Some(code) = b.block {
        return Err(IpcError {
            code: "invalid-value",
            detail: format!("destino recusado: {code}"),
        });
    }
    std::fs::create_dir_all(&b.dest).map_err(|e| IpcError::io(&e))?;

    let jobs: Vec<usize> = b
        .plan
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.step == Step::Copy)
        .map(|(n, _)| n)
        .collect();
    let total = jobs.len() as u64;
    let readers = readers_for_copy(copy_class(&b.entries, &b.dest));

    let pairs: Vec<(PathBuf, PathBuf)> = jobs
        .iter()
        .map(|&n| {
            let item = &b.plan.items[n];
            (item.src.clone(), b.dest.join(&item.to_rel))
        })
        .collect();
    let results = copy_all(&pairs, readers, cancel, |n| {
        let _ = app.emit(
            "consolidate://progress",
            JobProgress {
                done: n,
                total: Some(total),
                stage_key: "job-consolidate".into(),
            },
        );
    });
    let outcomes: BTreeMap<usize, Result<(), &'static str>> = jobs
        .iter()
        .zip(results)
        .filter_map(|(&idx, r)| r.map(|r| (idx, r)))
        .collect();
    let (mut moved, mut failed) = (Vec::new(), Vec::new());
    let (mut copied, mut already, mut reused, mut bytes) = (0usize, 0usize, 0usize, 0i64);
    let by_id: BTreeMap<TrackId, &Entry> = b.entries.iter().map(|e| (e.id, e)).collect();
    for (idx, item) in b.plan.items.iter().enumerate() {
        let Some(entry) = by_id.get(&item.id) else {
            continue;
        };
        let copy = match item.step {
            Step::Copy => match outcomes.get(&idx) {
                Some(Ok(())) => {
                    copied += 1;
                    bytes += item.size;
                    Some((item.src.clone(), b.dest.join(&item.to_rel)))
                }
                Some(Err(code)) => {
                    failed.push(Failure {
                        id: item.id.0,
                        code,
                    });
                    continue;
                }
                // Cancelado antes de chegar nela: fica onde está.
                None => continue,
            },
            Step::AlreadyThere => {
                already += 1;
                None
            }
            Step::Reuse => {
                reused += 1;
                None
            }
        };
        moved.push(Moved {
            id: item.id,
            from_source: entry.source_id,
            from_rel: entry.rel_path.clone(),
            to_rel: item.to_rel.clone(),
            copy,
            quick_hash: item.quick_hash.clone(),
        });
    }

    let when = now();
    let recorded = state.with_db(|c| {
        let r = consolidate::record(c, &b.dest_text, &moved, &Origin::User, when)?;
        Ok((r, djpro_db::edit::can_undo_redo(c)?.0))
    })?;
    let (released, workspace) = match &recorded.0 {
        Some((_, emptied)) => (
            emptied.clone(),
            Some(update_workspace(&state, &b.dest, emptied)?),
        ),
        None => (Vec::new(), None),
    };
    let missing = b
        .plan
        .missing
        .iter()
        .filter_map(|id| {
            let e = by_id.get(id)?;
            Some(MissingRow {
                id: id.0,
                title: title_of(e),
                from: e.path().to_string_lossy().replace('\\', "/"),
            })
        })
        .collect();
    Ok(ConsolidateDone {
        moved: moved.len(),
        copied,
        already,
        reused,
        failed,
        missing,
        released,
        canceled: cancel.is_canceled(),
        bytes,
        can_undo: recorded.1,
        workspace,
    })
}

/// A configuração da área passa a escanear o destino e deixa de escanear as pastas que
/// ficaram sem faixas (senão o próximo escaneamento traria os originais de volta).
fn update_workspace(state: &AppState, dest: &Path, released: &[String]) -> IpcResult<WorkspaceDto> {
    let mut g = lock(state);
    let ws = g.as_mut().ok_or_else(IpcError::no_workspace)?;
    let dest_text = db_path(dest);
    let known = ws
        .config
        .sources
        .iter()
        .any(|s| db_path(&ws.resolve_source(s)) == dest_text);
    if !known {
        ws.add_source(dest);
    }
    let gone: Vec<usize> = ws
        .config
        .sources
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let root = db_path(&ws.resolve_source(s));
            root != dest_text
                && released.iter().any(|r| {
                    r == &root || s.absolute_hint.as_deref().is_some_and(|h| db_path(h) == *r)
                })
        })
        .map(|(i, _)| i)
        .collect();
    for i in gone.into_iter().rev() {
        ws.config.sources.remove(i);
    }
    ws.save()?;
    Ok(WorkspaceDto::from(&*ws))
}

/// Gancho do desfazer/refazer: se a ação era uma consolidação, acerta a configuração da área.
pub(crate) fn after_history(
    state: &AppState,
    action: Option<&djpro_db::edit::ActionSummary>,
) -> IpcResult<()> {
    match action {
        Some(a) if a.description_key == "history-consolidate" => reconcile_config(state, a.id.0),
        _ => Ok(()),
    }
}

/// Depois de desfazer ou refazer uma consolidação, acerta as pastas do `.djpro`: quem voltou a
/// ter faixas é escaneado de novo; quem ficou sem nenhuma (o destino, ao desfazer) deixa de ser.
/// Sem isto, o próximo escaneamento traria as cópias do destino como faixas repetidas.
pub(crate) fn reconcile_config(state: &AppState, action: i64) -> IpcResult<()> {
    let touched = state.with_db(|c| consolidate::touched_sources(c, action))?;
    let mut g = lock(state);
    let ws = g.as_mut().ok_or_else(IpcError::no_workspace)?;
    let mut changed = false;
    for s in touched {
        let wanted = s.active && s.tracks > 0;
        let at = ws
            .config
            .sources
            .iter()
            .position(|c| db_path(&ws.resolve_source(c)) == s.root);
        match (wanted, at) {
            (true, None) => {
                ws.add_source(Path::new(&s.root));
                changed = true;
            }
            (false, Some(i)) => {
                ws.config.sources.remove(i);
                changed = true;
            }
            _ => {}
        }
    }
    if changed {
        ws.save()?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn copies_without_overwriting_and_keeps_the_modified_time() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.mp3");
        std::fs::write(&src, b"audio").unwrap();
        let dst = dir.path().join("novo/pasta/a.mp3");
        copy_one(&src, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"audio");
        assert_eq!(
            std::fs::metadata(&src).unwrap().modified().unwrap(),
            std::fs::metadata(&dst).unwrap().modified().unwrap()
        );
        // Nunca sobrescreve e não deixa temporário para trás.
        assert_eq!(copy_one(&src, &dst), Err("exists"));
        let left: Vec<_> = std::fs::read_dir(dst.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 1);
        assert_eq!(
            copy_one(
                &dir.path().join("nao-existe.mp3"),
                &dir.path().join("b.mp3")
            ),
            Err("missing")
        );
    }

    #[test]
    fn destination_inside_a_library_folder_is_refused() {
        let roots = ["D:/Musicas".to_owned(), "E:/Sets".to_owned()];
        assert_eq!(
            blocked(Path::new("D:/Musicas/Projeto"), &roots),
            Some("inside-source")
        );
        // A própria pasta da biblioteca é um destino válido (junta tudo nela).
        assert_eq!(blocked(Path::new("D:/Musicas"), &roots), None);
        assert_eq!(blocked(Path::new("F:/Novo"), &roots), None);
        assert_eq!(blocked(Path::new(""), &roots), Some("empty"));
    }

    /// Aceite da #102: pastas em três dispositivos viram um projeto só, com todas as faixas
    /// existindo no destino, nomes repetidos sem sobrescrever, ausente listada, e o desfazer
    /// devolve os caminhos de antes.
    #[test]
    fn three_devices_become_one_destination_and_undo_restores_the_paths() {
        use djpro_db::{
            edit,
            library::{ScannedTrack, ensure_source, upsert_scanned},
        };
        let dir = tempfile::tempdir().unwrap();
        let mut conn = djpro_db::open_in_memory().unwrap();
        let tx = conn.transaction().unwrap();
        for (name, files) in [
            ("hd", ["a.mp3", "dup.mp3"]),
            ("ssd", ["b.mp3", "dup.mp3"]),
            ("usb", ["c.mp3", "gone.mp3"]),
        ] {
            let root = dir.path().join(name);
            std::fs::create_dir_all(&root).unwrap();
            let id = ensure_source(&tx, &db_path(&root), 0).unwrap();
            let tracks: Vec<ScannedTrack> = files
                .iter()
                .map(|f| ScannedTrack {
                    rel_path: (*f).into(),
                    quick_hash: format!("{name}{f}"),
                    format: "mp3".into(),
                    file_size: 4,
                    ..ScannedTrack::default()
                })
                .collect();
            for f in &files[..1] {
                std::fs::write(root.join(f), b"1111").unwrap();
            }
            std::fs::write(root.join("dup.mp3"), name.as_bytes()).unwrap();
            upsert_scanned(&tx, id, &tracks, 1).unwrap();
        }
        tx.commit().unwrap();
        // `gone.mp3` nunca existiu em disco: marcada como ausente.
        conn.execute(
            "UPDATE track SET status = 'missing' WHERE rel_path = 'gone.mp3'",
            [],
        )
        .unwrap();

        let dest = dir.path().join("projeto");
        let dest_text = db_path(&dest);
        let entries = consolidate::entries(&conn).unwrap();
        let at = DiskDest {
            root: dest.clone(),
            in_db: HashSet::new(),
        };
        let plan = consolidate::plan(&entries, &dest_text, Layout::Flat, &at);
        assert_eq!(plan.missing.len(), 1);
        let pairs: Vec<_> = plan
            .items
            .iter()
            .map(|i| (i.src.clone(), dest.join(&i.to_rel)))
            .collect();
        let results = copy_all(&pairs, 1, &CancelToken::default(), |_| {});
        assert!(results.iter().all(|r| matches!(r, Some(Ok(())))));
        let moved: Vec<Moved> = plan
            .items
            .iter()
            .zip(&entries.iter().filter(|e| !e.missing).collect::<Vec<_>>())
            .map(|(i, e)| Moved {
                id: i.id,
                from_source: e.source_id,
                from_rel: e.rel_path.clone(),
                to_rel: i.to_rel.clone(),
                copy: Some((i.src.clone(), dest.join(&i.to_rel))),
                quick_hash: None,
            })
            .collect();
        let (_, released) = consolidate::record(&mut conn, &dest_text, &moved, &Origin::User, 9)
            .unwrap()
            .unwrap();
        // `usb` ainda tem a ausente: continua na biblioteca. As outras duas saíram.
        assert_eq!(released.len(), 2);

        // Todas as faixas presentes tocam no destino; os dois `dup.mp3` conviveram.
        let after = consolidate::entries(&conn).unwrap();
        for e in after.iter().filter(|e| !e.missing) {
            assert_eq!(e.root, dest_text);
            assert!(e.path().is_file(), "{} não existe", e.path().display());
        }
        assert_eq!(std::fs::read(dest.join("dup.mp3")).unwrap(), b"hd");
        assert_eq!(std::fs::read(dest.join("dup (2).mp3")).unwrap(), b"ssd");
        // Os originais continuam onde estavam.
        assert!(dir.path().join("hd/a.mp3").is_file());

        edit::undo(&mut conn, 10).unwrap().unwrap();
        let back = consolidate::entries(&conn).unwrap();
        assert!(back.iter().all(|e| e.root != dest_text));
        assert_eq!(back.len(), 6);
    }

    #[test]
    fn same_name_files_from_two_folders_both_land_in_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("hd"), dir.path().join("usb"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("x.mp3"), b"um").unwrap();
        std::fs::write(b.join("x.mp3"), b"dois").unwrap();
        let mk = |id: i64, s: i64, root: &Path, size: i64| Entry {
            id: TrackId(id),
            source_id: s,
            root: db_path(root),
            rel_path: "x.mp3".into(),
            size,
            quick_hash: None,
            missing: false,
            title: None,
            artist: None,
        };
        let entries = [mk(1, 1, &a, 2), mk(2, 2, &b, 4)];
        let dest = dir.path().join("projeto");
        let at = DiskDest {
            root: dest.clone(),
            in_db: HashSet::new(),
        };
        let plan = consolidate::plan(&entries, &db_path(&dest), Layout::Flat, &at);
        for item in &plan.items {
            copy_one(&item.src, &dest.join(&item.to_rel)).unwrap();
        }
        assert_eq!(std::fs::read(dest.join("x.mp3")).unwrap(), b"um");
        assert_eq!(std::fs::read(dest.join("x (2).mp3")).unwrap(), b"dois");
    }

    /// Benchmark manual da cópia: 1 arquivo por vez × vários ao mesmo tempo, em arquivos/s e MB/s.
    ///
    /// `cargo test -p djpro-app --release -- --ignored --nocapture bench_consolidacao`
    ///
    /// Variáveis: `DJPRO_BENCH_DIR` (pasta de origem com músicas; sem ela usa arquivos sintéticos
    /// de 8 MiB), `DJPRO_BENCH_DEST` (pasta de destino, só para escrita; padrão: temporária),
    /// `DJPRO_BENCH_COUNT` (arquivos por configuração, padrão 20). Cada configuração copia uma
    /// fatia diferente da origem (disco a frio) para uma pasta nova no destino, e tudo é apagado
    /// ao fim. A memória é constante: a cópia é em fluxo, nunca o arquivo inteiro na RAM.
    #[test]
    #[ignore = "benchmark manual"]
    #[allow(clippy::print_stdout, clippy::cast_possible_truncation)]
    fn bench_consolidacao() {
        use std::time::Instant;
        let count: usize = std::env::var("DJPRO_BENCH_COUNT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(20);
        let scratch = tempfile::tempdir().unwrap();
        let sources: Vec<PathBuf> = if let Some(dir) = std::env::var_os("DJPRO_BENCH_DIR") {
            let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_file()
                        && !p
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("._"))
                })
                .collect();
            v.sort();
            v
        } else {
            (0..count * 2)
                .map(|n| {
                    let p = scratch.path().join(format!("s{n}.wav"));
                    std::fs::write(&p, vec![n as u8; 8 * 1024 * 1024]).unwrap();
                    p
                })
                .collect()
        };
        let dest_base = std::env::var_os("DJPRO_BENCH_DEST")
            .map_or_else(|| scratch.path().join("dest"), PathBuf::from);
        let count = count.min(sources.len() / 2);
        assert!(count > 0, "poucos arquivos para 2 fatias");
        let auto = readers_for_copy(DiskClass::Ssd);
        println!(
            "{count} arquivos por configuração; automático em SSD = {auto} cópias ao mesmo tempo"
        );
        for (n, (label, readers)) in [("1 por vez (HD/USB)", 1), ("automático em SSD", auto)]
            .into_iter()
            .enumerate()
        {
            let slice = &sources[n * count..(n + 1) * count];
            let run_dir = dest_base.join(format!("bench-{n}"));
            let pairs: Vec<_> = slice
                .iter()
                .map(|p| (p.clone(), run_dir.join(p.file_name().unwrap())))
                .collect();
            let bytes: u64 = slice
                .iter()
                .map(|p| std::fs::metadata(p).unwrap().len())
                .sum();
            let t = Instant::now();
            let r = copy_all(&pairs, readers, &CancelToken::default(), |_| {});
            let secs = t.elapsed().as_secs_f64();
            assert!(r.iter().all(|r| matches!(r, Some(Ok(())))));
            #[allow(clippy::cast_precision_loss)]
            let (fps, mbps) = (count as f64 / secs, bytes as f64 / 1_048_576.0 / secs);
            println!(
                "{label:>20}: {secs:6.2} s · {fps:6.1} arquivos/s · {mbps:7.1} MB/s ({readers} cópias)"
            );
            let _ = std::fs::remove_dir_all(&run_dir);
        }
    }
}
