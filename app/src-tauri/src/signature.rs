//! Módulo de assinatura (spec §7.4): calcula `audio_hash` e fingerprint das faixas em segundo
//! plano, em paralelo, e avisa o andamento por eventos (`signature://progress|done`). No mesmo
//! passe de decodificação sai o vetor de timbre da similaridade básica (§7.6).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

use djpro_analysis::{signature::SIGNATURE_VERSION, timbre::TIMBRE_VERSION};
use djpro_core::jobs::{CancelToken, JobProgress};
use djpro_db::signature::{self, Computed};
use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    state::{AppState, guard},
    workers::{self, DiskClass},
};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SignatureDone {
    computed: u64,
    /// Faixas sem assinatura possível (curtas demais ou ilegíveis).
    failed: u64,
    canceled: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct SignatureStatus {
    /// Faixas com assinatura válida.
    done: i64,
    total: i64,
    running: bool,
}

#[tauri::command]
pub(crate) fn signature_status(state: State<'_, AppState>) -> IpcResult<SignatureStatus> {
    let (done, total) =
        state.with_db(|c| signature::coverage(c, SIGNATURE_VERSION, TIMBRE_VERSION))?;
    Ok(SignatureStatus {
        done,
        total,
        running: guard(&state.signature).is_some(),
    })
}

/// Inicia o cálculo das assinaturas pendentes. Retorna na hora; o resultado chega por evento.
/// `sources` limita a análise a algumas pastas da biblioteca (ids de `folders_list`); sem ele,
/// analisa todas.
#[tauri::command]
pub(crate) fn signature_start(
    app: AppHandle,
    state: State<'_, AppState>,
    sources: Option<Vec<i64>>,
) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = guard(&state.signature);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };

    std::thread::Builder::new()
        .name("signature".into())
        .spawn(move || {
            let result = run(&ws.cache_dir(), &app, &cancel, sources.as_deref());
            *guard(&app.state::<AppState>().signature) = None;
            let emitted = match result {
                Ok(done) => app.emit("signature://done", done),
                Err(e) => app.emit("signature://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da assinatura");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn signature_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.signature).as_ref() {
        t.cancel();
    }
}

/// Guarda o resultado da análise de áudio de uma faixa: assinatura e timbre. Faixa que falhou
/// também é marcada (vetor vazio), para não ser tentada de novo. `true` se a análise deu certo.
pub(crate) fn store(
    conn: &rusqlite::Connection,
    id: djpro_core::ids::TrackId,
    result: djpro_audio::Result<djpro_audio::AudioAnalysis>,
    now: i64,
) -> IpcResult<bool> {
    let (stored, timbre) = match result {
        Ok(a) => (
            Some(Computed {
                audio_hash: a.signature.audio_hash,
                fingerprint: a.signature.fingerprint,
                duration_ms: i64::try_from(a.signature.duration_ms).unwrap_or(i64::MAX),
            }),
            a.timbre.map(|v| djpro_analysis::timbre::encode(&v)),
        ),
        Err(_) => (None, None),
    };
    signature::save(conn, id, SIGNATURE_VERSION, stored.as_ref(), now)?;
    djpro_db::timbre::save(conn, id, TIMBRE_VERSION, timbre.as_deref())?;
    Ok(stored.is_some())
}

/// Arquivos maiores que isto (WAV/AIFF longos) não vão inteiros para a memória: são
/// decodificados direto do disco, como antes.
const MAX_IN_MEMORY: u64 = 256 * 1024 * 1024;

/// Uma faixa já lida do disco, pronta para analisar sem voltar a ele.
struct Job {
    id: djpro_core::ids::TrackId,
    path: PathBuf,
    data: std::io::Result<Option<Vec<u8>>>,
}

/// Lê o arquivo inteiro de uma vez (leitura sequencial). `None` nos dados = grande demais.
fn load(id: djpro_core::ids::TrackId, path: &Path) -> Job {
    let data = std::fs::metadata(path).and_then(|m| {
        if m.len() > MAX_IN_MEMORY {
            Ok(None)
        } else {
            std::fs::read(path).map(Some)
        }
    });
    Job {
        id,
        path: path.to_owned(),
        data,
    }
}

impl Job {
    fn analyze(self) -> djpro_audio::Result<djpro_audio::AudioAnalysis> {
        match self.data {
            Ok(Some(bytes)) => {
                djpro_audio::analyze_bytes(bytes, self.path.extension().and_then(|e| e.to_str()))
            }
            Ok(None) => djpro_audio::analyze_file(&self.path),
            Err(e) => Err(e.into()),
        }
    }
}

/// Lê e analisa as faixas de `pending` (na ordem dada) e entrega cada resultado a `on_result`,
/// em série, na thread que chamou.
///
/// - `n_readers` threads leem arquivos inteiros para a memória (1 em HD: leitura em sequência);
/// - um pool de `n_workers` decodifica e calcula a partir da memória;
/// - a fila entre os dois tem `n_workers` lugares, o que limita os arquivos na memória.
fn analyze_all(
    pending: &[(djpro_core::ids::TrackId, PathBuf)],
    cancel: &CancelToken,
    n_workers: usize,
    n_readers: usize,
    mut on_result: impl FnMut(
        djpro_core::ids::TrackId,
        djpro_audio::Result<djpro_audio::AudioAnalysis>,
    ) -> IpcResult<()>,
) -> IpcResult<()> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(n_workers.max(1))
        .thread_name(|i| format!("assinatura-{i}"))
        .build()
        .map_err(|e| IpcError::internal(&e.to_string()))?;
    let (job_tx, job_rx) = mpsc::sync_channel::<Job>(n_workers.max(1));
    let (tx, rx) = mpsc::channel();
    let next = AtomicUsize::new(0);

    std::thread::scope(|scope| -> IpcResult<()> {
        for _ in 0..n_readers.max(1) {
            let job_tx = job_tx.clone();
            let next = &next;
            scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((id, path)) = pending.get(i) else {
                        break;
                    };
                    if cancel.is_canceled() || job_tx.send(load(*id, path)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(job_tx);
        scope.spawn(move || {
            pool.install(|| {
                job_rx
                    .into_iter()
                    .par_bridge()
                    .for_each_with(tx, |tx, job| {
                        if !cancel.is_canceled() {
                            let _ = tx.send((job.id, job.analyze()));
                        }
                    });
            });
        });
        for (id, result) in rx {
            on_result(id, result)?;
        }
        Ok(())
    })
}

fn run(
    cache_dir: &std::path::Path,
    app: &AppHandle,
    cancel: &CancelToken,
    sources: Option<&[i64]>,
) -> IpcResult<SignatureDone> {
    let conn = djpro_db::open(cache_dir)?;
    let pending = signature::pending_in(&conn, SIGNATURE_VERSION, TIMBRE_VERSION, sources)?;
    let total = pending.len() as u64;
    let (mut computed, mut failed, mut seen) = (0u64, 0u64, 0u64);

    // O disco é o gargalo em HD: poucos leitores, em ordem de caminho, e a decodificação (que é
    // a parte cara de CPU) roda em memória, num pool limitado ao que a máquina aguenta.
    let mut pending = pending;
    pending.sort_by(|a, b| a.1.cmp(&b.1));
    let class = pending
        .first()
        .map_or(DiskClass::Slow, |(_, p)| workers::disk_class(p));
    let n_workers = workers::worker_count();
    let n_readers = workers::readers_for(class, n_workers);
    tracing::info!(
        faixas = total,
        workers = n_workers,
        leitores = n_readers,
        ssd = class == DiskClass::Ssd,
        "assinatura iniciada"
    );
    analyze_all(&pending, cancel, n_workers, n_readers, |id, result| {
        let now = jiff::Timestamp::now().as_second();
        if store(&conn, id, result, now)? {
            computed += 1;
        } else {
            failed += 1;
        }
        seen += 1;
        if seen % 5 == 0 || seen == total {
            let _ = app.emit(
                "signature://progress",
                JobProgress {
                    done: seen,
                    total: Some(total),
                    stage_key: "job-signature".into(),
                },
            );
        }
        Ok(())
    })?;
    Ok(SignatureDone {
        computed,
        failed,
        canceled: cancel.is_canceled(),
    })
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::print_stdout
)]
mod tests {
    use std::time::Instant;

    use djpro_core::ids::TrackId;

    use super::*;

    /// WAV mono de `seconds` s, com notas que mudam pela semente (cada faixa é diferente).
    fn write_wav(path: &Path, seed: u32, seconds: u32) {
        let rate = 22_050_u32;
        let mut data = Vec::new();
        for i in 0..rate * seconds {
            let t = i as f32 / rate as f32;
            let hz = 200.0 + ((t * 3.0) as u32 * 37 + seed * 53) as f32 % 900.0;
            let v = ((std::f32::consts::TAU * hz * t).sin() * 0.5 * 32767.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
        }
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        std::fs::write(path, w).unwrap();
    }

    fn library(dir: &Path, n: u32, seconds: u32) -> Vec<(TrackId, PathBuf)> {
        (0..n)
            .map(|i| {
                let p = dir.join(format!("faixa-{i:03}.wav"));
                write_wav(&p, i, seconds);
                (TrackId(i64::from(i) + 1), p)
            })
            .collect()
    }

    #[test]
    fn analyzes_every_track_once_whatever_the_readers_and_workers() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = library(dir.path(), 9, 4);
        // Um arquivo ilegível vira erro só dele; os outros seguem.
        std::fs::write(dir.path().join("zz-quebrado.wav"), b"nao e audio").unwrap();
        lib.push((TrackId(99), dir.path().join("zz-quebrado.wav")));
        lib.push((TrackId(100), dir.path().join("nao-existe.wav")));

        let mut baseline: Option<Vec<(i64, String)>> = None;
        for (workers, readers) in [(1, 1), (3, 1), (4, 2)] {
            let mut ok = Vec::new();
            let mut failed = Vec::new();
            analyze_all(&lib, &CancelToken::default(), workers, readers, |id, r| {
                match r {
                    Ok(a) => ok.push((id.0, a.signature.audio_hash)),
                    Err(_) => failed.push(id.0),
                }
                Ok(())
            })
            .unwrap();
            ok.sort();
            failed.sort_unstable();
            assert_eq!(ok.len(), 9, "{workers}x{readers}");
            assert_eq!(failed, vec![99, 100]);
            // O resultado não depende de como o trabalho foi dividido.
            assert_eq!(*baseline.get_or_insert_with(|| ok.clone()), ok);
        }
    }

    #[test]
    fn canceling_stops_the_work_early() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), 12, 4);
        let cancel = CancelToken::default();
        let mut seen = 0;
        analyze_all(&lib, &cancel, 2, 1, |_, _| {
            seen += 1;
            cancel.cancel();
            Ok(())
        })
        .unwrap();
        assert!(seen < 12, "analisou {seen} de 12 mesmo cancelado");
    }

    /// Benchmark manual (spec §13.5): faixas/s e MB/s do passe de assinatura em várias
    /// configurações, contra o jeito antigo (todos os núcleos lendo do disco ao mesmo tempo).
    /// `cargo test -p djpro-app --release -- --ignored --nocapture bench_assinatura`
    ///
    /// Variáveis (só leitura na pasta medida):
    /// - `DJPRO_BENCH_DIR`: pasta com as músicas (por exemplo, num HD USB). Sem ela, usa WAVs
    ///   sintéticos numa pasta temporária;
    /// - `DJPRO_BENCH_COUNT`: arquivos por configuração (padrão 40);
    /// - `DJPRO_BENCH_SKIP`: arquivos a pular no começo da pasta (padrão 0), para repetir a
    ///   medição em outras faixas;
    /// - `DJPRO_BENCH_REVERSE`: se definida, roda as configurações na ordem inversa.
    ///
    /// Cada configuração recebe uma fatia diferente e sem sobreposição (ordenada por nome), para
    /// que todas leiam o disco a frio e o cache do sistema não invalide a comparação.
    #[test]
    #[ignore = "benchmark manual"]
    fn bench_assinatura() {
        let env_num = |name: &str, default: usize| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(default)
        };
        let auto = workers::worker_count();
        // Configuração: (nome, workers, leitores); `None` = jeito antigo.
        let mut configs: Vec<(String, Option<(usize, usize)>)> = vec![
            ("antigo (par_iter, do disco)".into(), None),
            ("novo 1 worker x 1 leitor".into(), Some((1, 1))),
            (format!("novo {auto} workers x 1 leitor"), Some((auto, 1))),
            (format!("novo {auto} workers x 2 leitores"), Some((auto, 2))),
            (format!("novo {auto} workers x 4 leitores"), Some((auto, 4))),
        ];
        if std::env::var_os("DJPRO_BENCH_REVERSE").is_some() {
            configs.reverse();
        }

        let tmp = tempfile::tempdir().unwrap();
        let (mut files, count): (Vec<PathBuf>, usize) =
            if let Some(dir) = std::env::var_os("DJPRO_BENCH_DIR") {
                let audio = ["mp3", "flac", "wav", "m4a", "aiff", "aif", "ogg"];
                let files = std::fs::read_dir(dir)
                    .unwrap()
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.is_file()
                            && !p
                                .file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| n.starts_with("._"))
                            && p.extension()
                                .and_then(|e| e.to_str())
                                .is_some_and(|e| audio.contains(&e.to_lowercase().as_str()))
                    })
                    .collect();
                (files, env_num("DJPRO_BENCH_COUNT", 40))
            } else {
                let n = env_num("DJPRO_BENCH_COUNT", 40);
                let lib = library(tmp.path(), (n * configs.len()) as u32, 30);
                (lib.into_iter().map(|(_, p)| p).collect(), n)
            };
        files.sort();
        let files: Vec<PathBuf> = files
            .into_iter()
            .skip(env_num("DJPRO_BENCH_SKIP", 0))
            .collect();
        let count = count.min(files.len() / configs.len());
        assert!(count > 0, "poucos arquivos para {} fatias", configs.len());
        println!(
            "{count} arquivos por configuração ({} fatias sem sobreposição), {auto} workers automáticos",
            configs.len()
        );

        for (k, (name, cfg)) in configs.iter().enumerate() {
            let slice: Vec<(TrackId, PathBuf)> = files[k * count..(k + 1) * count]
                .iter()
                .zip(1..)
                .map(|(p, i)| (TrackId(i), p.clone()))
                .collect();
            let bytes: u64 = slice
                .iter()
                .filter_map(|(_, p)| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .sum();
            let t = Instant::now();
            match cfg {
                None => slice.par_iter().for_each(|(_, p)| {
                    let _ = djpro_audio::analyze_file(p);
                }),
                Some((w, r)) => {
                    analyze_all(&slice, &CancelToken::default(), *w, *r, |_, _| Ok(())).unwrap();
                }
            }
            let secs = t.elapsed().as_secs_f64();
            println!(
                "{name:<34} {secs:7.2} s  {:6.2} faixas/s  {:6.1} MB/s  ({} MB)",
                count as f64 / secs,
                bytes as f64 / 1_048_576.0 / secs,
                bytes >> 20
            );
        }
    }
}
