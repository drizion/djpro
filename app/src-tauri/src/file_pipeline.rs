//! Leitura sequencial + cálculo em paralelo, compartilhados pelos processos que analisam o
//! áudio das faixas (assinatura, BPM, tom e energia; spec §13.5).
//!
//! O disco é um recurso à parte da CPU: `n_readers` threads leem arquivos **inteiros** para a
//! memória (1 em HD/USB, em ordem de caminho) e um pool limitado de `n_workers` decodifica e
//! calcula a partir da memória. A fila entre os dois tem `n_workers` lugares, o que limita os
//! arquivos na memória ao mesmo tempo, qualquer que seja o tamanho da biblioteca.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

use djpro_core::{ids::TrackId, jobs::CancelToken};
use rayon::prelude::*;

use crate::{
    error::{IpcError, IpcResult},
    workers::{self, DiskClass},
};

/// Arquivos maiores que isto (WAV/AIFF longos) não vão inteiros para a memória: são
/// decodificados direto do disco.
pub(crate) const MAX_IN_MEMORY: u64 = 256 * 1024 * 1024;

/// Uma faixa já lida do disco, pronta para decodificar sem voltar a ele.
pub(crate) struct Loaded {
    pub(crate) id: TrackId,
    pub(crate) path: PathBuf,
    /// `None` = grande demais para a memória (decodifica do disco).
    pub(crate) data: io::Result<Option<Vec<u8>>>,
}

/// Lê o arquivo inteiro de uma vez (leitura sequencial).
pub(crate) fn load(id: TrackId, path: &Path) -> Loaded {
    let data = std::fs::metadata(path).and_then(|m| {
        if m.len() > MAX_IN_MEMORY {
            Ok(None)
        } else {
            std::fs::read(path).map(Some)
        }
    });
    Loaded {
        id,
        path: path.to_owned(),
        data,
    }
}

impl Loaded {
    fn extension(&self) -> Option<&str> {
        self.path.extension().and_then(|e| e.to_str())
    }

    /// Decodifica em mono, da memória (ou do disco, se o arquivo era grande demais).
    pub(crate) fn decode_mono(self, sink: impl FnMut(&[f32], u32)) -> djpro_audio::Result<u32> {
        let ext = self.extension().map(str::to_owned);
        match self.data {
            Ok(Some(bytes)) => djpro_audio::decode_mono_bytes(bytes, ext.as_deref(), sink),
            Ok(None) => djpro_audio::decode_mono(&self.path, sink),
            Err(e) => Err(e.into()),
        }
    }

    /// Decodifica intercalado (estéreo), da memória ou do disco.
    pub(crate) fn decode_interleaved(
        self,
        sink: impl FnMut(&[f32], usize, u32),
    ) -> djpro_audio::Result<u32> {
        let ext = self.extension().map(str::to_owned);
        match self.data {
            Ok(Some(bytes)) => djpro_audio::decode_interleaved_bytes(bytes, ext.as_deref(), sink),
            Ok(None) => djpro_audio::decode_interleaved(&self.path, sink),
            Err(e) => Err(e.into()),
        }
    }
}

/// Quantos workers e leitores usar para `items` (já na ordem em que serão lidos).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Plan {
    pub(crate) workers: usize,
    pub(crate) readers: usize,
    pub(crate) ssd: bool,
}

/// Ordena `items` por caminho (leitura sequencial) e decide workers e leitores conforme a
/// máquina e o disco da primeira faixa (spec §13.5).
pub(crate) fn plan(items: &mut [(TrackId, PathBuf)]) -> Plan {
    items.sort_by(|a, b| a.1.cmp(&b.1));
    let class = items
        .first()
        .map_or(DiskClass::Slow, |(_, p)| workers::disk_class(p));
    let workers = workers::worker_count();
    Plan {
        workers,
        readers: workers::readers_for(class, workers),
        ssd: class == DiskClass::Ssd,
    }
}

/// Lê e processa as faixas de `items` (na ordem dada) e entrega cada resultado a `on_result`,
/// em série, na thread que chamou.
///
/// - `n_readers` threads leem arquivos inteiros para a memória;
/// - um pool de `n_workers` roda `work` a partir da memória;
/// - a fila entre os dois tem `n_workers` lugares.
pub(crate) fn run<T: Send>(
    items: &[(TrackId, PathBuf)],
    cancel: &CancelToken,
    n_workers: usize,
    n_readers: usize,
    thread_name: &'static str,
    work: impl Fn(Loaded) -> T + Sync,
    mut on_result: impl FnMut(TrackId, T) -> IpcResult<()>,
) -> IpcResult<()> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(n_workers.max(1))
        .thread_name(move |i| format!("{thread_name}-{i}"))
        .build()
        .map_err(|e| IpcError::internal(&e.to_string()))?;
    let (job_tx, job_rx) = mpsc::sync_channel::<Loaded>(n_workers.max(1));
    let (tx, rx) = mpsc::channel();
    let next = AtomicUsize::new(0);
    let work = &work;

    std::thread::scope(|scope| -> IpcResult<()> {
        for _ in 0..n_readers.max(1) {
            let job_tx = job_tx.clone();
            let next = &next;
            scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((id, path)) = items.get(i) else {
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
                            let id = job.id;
                            let _ = tx.send((id, work(job)));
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

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    clippy::too_many_lines
)]
mod tests {
    use std::time::Instant;

    use super::*;

    /// WAV mono de `seconds` s com tons que mudam pela semente.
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

    /// Amostras decodificadas (mono) de uma faixa; `None` se não deu.
    fn samples(job: Loaded) -> Option<usize> {
        let mut n = 0;
        job.decode_mono(|b, _| n += b.len()).ok()?;
        Some(n)
    }

    #[test]
    fn every_track_is_processed_once_whatever_the_workers_and_readers() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = library(dir.path(), 9, 3);
        lib.push((TrackId(99), dir.path().join("nao-existe.wav")));
        let mut baseline = None;
        for (workers, readers) in [(1, 1), (3, 1), (3, 2), (2, 4)] {
            let mut got = Vec::new();
            run(
                &lib,
                &CancelToken::default(),
                workers,
                readers,
                "teste",
                samples,
                |id, r| {
                    got.push((id.0, r));
                    Ok(())
                },
            )
            .unwrap();
            got.sort_unstable();
            assert_eq!(got.len(), 10, "{workers}x{readers}");
            assert_eq!(got.last().unwrap(), &(99, None), "arquivo ausente falha");
            assert!(got[..9].iter().all(|(_, r)| r.is_some_and(|n| n > 0)));
            assert_eq!(*baseline.get_or_insert_with(|| got.clone()), got);
        }
    }

    #[test]
    fn big_files_are_decoded_from_disk_with_the_same_result() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), 1, 3);
        let (id, path) = &lib[0];
        let in_memory = samples(load(*id, path));
        let from_disk = samples(Loaded {
            id: *id,
            path: path.clone(),
            data: Ok(None),
        });
        assert!(in_memory.is_some());
        assert_eq!(in_memory, from_disk);
    }

    #[test]
    fn canceling_stops_the_work_early() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), 12, 2);
        let cancel = CancelToken::default();
        let mut seen = 0;
        run(&lib, &cancel, 2, 1, "teste", samples, |_, _| {
            seen += 1;
            cancel.cancel();
            Ok(())
        })
        .unwrap();
        assert!(seen < 12, "parou no meio ({seen} de 12)");
    }

    /// Benchmark manual de BPM, tom e energia: jeito antigo (`par_iter` no pool global, cada
    /// thread decodificando direto do disco) × jeito novo (leitor sequencial + workers).
    ///
    /// `cargo test -p djpro-app --release -- --ignored --nocapture bench_analises`
    ///
    /// Variáveis (só leitura na pasta medida): `DJPRO_BENCH_DIR` (pasta com músicas; sem ela usa
    /// WAVs sintéticos), `DJPRO_BENCH_COUNT` (arquivos por configuração, padrão 20) e
    /// `DJPRO_BENCH_SKIP`. Cada configuração lê uma fatia diferente (disco a frio).
    #[test]
    #[ignore = "benchmark manual"]
    fn bench_analises() {
        use crate::{bpm, energy, key};

        let env_num = |name: &str, default: usize| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(default)
        };
        let count = env_num("DJPRO_BENCH_COUNT", 20);
        let tmp = tempfile::tempdir().unwrap();
        let mut files: Vec<PathBuf> = if let Some(dir) = std::env::var_os("DJPRO_BENCH_DIR") {
            let audio = ["mp3", "flac", "wav", "m4a", "aiff", "aif", "ogg"];
            std::fs::read_dir(dir)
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
                .collect()
        } else {
            library(tmp.path(), (count * 6) as u32, 30)
                .into_iter()
                .map(|(_, p)| p)
                .collect()
        };
        files.sort();
        let files: Vec<PathBuf> = files
            .into_iter()
            .skip(env_num("DJPRO_BENCH_SKIP", 0))
            .collect();
        let count = count.min(files.len() / 6);
        assert!(count > 0, "poucos arquivos para 6 fatias");
        let auto = workers::worker_count();
        println!("{count} arquivos por configuração, {auto} workers automáticos");

        let module = bpm::module_for(70.0, 180.0, Vec::new(), &[]);
        let bpm_work = |j: Loaded| bpm::analyze_loaded(&module, j).is_some();
        let key_work = |j: Loaded| key::analyze_loaded(j).is_some();
        let energy_work = |j: Loaded| energy::measure_loaded(j).is_some();
        let works: [(&str, &(dyn Fn(Loaded) -> bool + Sync)); 3] = [
            ("BPM", &bpm_work),
            ("tom", &key_work),
            ("energia", &energy_work),
        ];

        let mut slice = 0;
        for (name, work) in works {
            for old in [true, false] {
                let items: Vec<(TrackId, PathBuf)> = files[slice * count..(slice + 1) * count]
                    .iter()
                    .zip(1..)
                    .map(|(p, i)| (TrackId(i), p.clone()))
                    .collect();
                slice += 1;
                let bytes: u64 = items
                    .iter()
                    .filter_map(|(_, p)| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .sum();
                let t = Instant::now();
                if old {
                    items.par_iter().for_each(|(id, p)| {
                        let _ = work(Loaded {
                            id: *id,
                            path: p.clone(),
                            data: Ok(None),
                        });
                    });
                } else {
                    let mut items = items.clone();
                    let plan = plan(&mut items);
                    run(
                        &items,
                        &CancelToken::default(),
                        plan.workers,
                        plan.readers,
                        "bench",
                        work,
                        |_, _| Ok(()),
                    )
                    .unwrap();
                }
                let secs = t.elapsed().as_secs_f64();
                println!(
                    "{name:<8} {:<26} {secs:7.2} s  {:6.2} faixas/s  {:6.1} MB/s  ({} MB)",
                    if old {
                        "antigo (par_iter, disco)"
                    } else {
                        "novo (leitor + workers)"
                    },
                    count as f64 / secs,
                    bytes as f64 / 1_048_576.0 / secs,
                    bytes >> 20
                );
            }
        }
        if let Ok(status) = std::fs::read_to_string("/proc/self/status")
            && let Some(l) = status.lines().find(|l| l.starts_with("VmHWM"))
        {
            println!("pico de memória do processo: {}", l.trim());
        }
    }
}
