//! Passada única de análise (spec §13.5, "ler uma vez, decodificar uma vez"): decodifica a
//! faixa **uma só vez** e alimenta, no mesmo passe, a assinatura, o timbre, o BPM, o tom e a
//! energia (loudness). Hoje cada um desses processos abre e decodifica o arquivo sozinho (4
//! decodificações por faixa); aqui sobra uma.
//!
//! Esta etapa é só o motor (resultado idêntico ao dos processos separados, coberto por teste, e
//! benchmark `bench_passada`). Ligar à interface é um passo à parte.

// Ainda sem chamador fora dos testes: entra na interface no próximo passo.
#![allow(dead_code)]

use djpro_analysis::{
    loudness::{Loudness, LoudnessMeter},
    signature::SignatureBuilder,
    timbre::TimbreBuilder,
};
use djpro_modules::{
    Module, Suggestion, TrackView,
    builtin::{bpm::BpmModule, key::KeyModule},
};

use crate::file_pipeline::Loaded;

/// O que calcular nesta passada. Só o que for pedido custa CPU e memória.
pub(crate) struct Wants<'a> {
    /// Assinatura (hash do áudio + fingerprint) e timbre, no mesmo passe.
    pub(crate) signature: bool,
    pub(crate) bpm: Option<&'a BpmModule>,
    pub(crate) key: bool,
    pub(crate) energy: bool,
}

/// Resultado da passada: cada campo é `None` se não foi pedido ou se aquela análise falhou.
#[derive(Debug, Default)]
pub(crate) struct PassResult {
    pub(crate) audio: Option<djpro_audio::AudioAnalysis>,
    pub(crate) bpm: Option<Vec<Suggestion>>,
    pub(crate) key: Option<Suggestion>,
    pub(crate) loudness: Option<Loudness>,
    /// Taxa de amostragem; `None` se o arquivo nem decodificou.
    pub(crate) rate: Option<u32>,
}

/// Decodifica a faixa uma vez e roda as análises pedidas.
pub(crate) fn analyze(job: Loaded, wants: &Wants<'_>) -> PassResult {
    let want_pcm = wants.bpm.is_some() || wants.key;
    let mut pcm: Vec<f32> = Vec::new();
    let mut mono: Vec<f32> = Vec::new();
    let mut sig: Option<(SignatureBuilder, Option<TimbreBuilder>)> = None;
    let mut sig_failed = false;
    let mut meter: Option<LoudnessMeter> = None;

    let decoded = job.decode_interleaved(|block, channels, rate| {
        if wants.energy {
            meter
                .get_or_insert_with(|| LoudnessMeter::new(rate, channels))
                .push(block);
        }
        if !(wants.signature || want_pcm) {
            return;
        }
        // Mesma média dos canais que `decode_mono` (resultado idêntico ao dos processos antigos).
        #[allow(clippy::cast_precision_loss)]
        {
            mono.clear();
            mono.extend(
                block
                    .chunks_exact(channels)
                    .map(|f| f.iter().sum::<f32>() / channels as f32),
            );
        }
        if wants.signature && !sig_failed {
            if sig.is_none() {
                match SignatureBuilder::new(rate) {
                    Ok(b) => sig = Some((b, TimbreBuilder::new(rate).ok())),
                    Err(_) => sig_failed = true,
                }
            }
            if let Some((s, t)) = sig.as_mut() {
                s.push(&mono);
                if let Some(t) = t.as_mut() {
                    t.push(&mono);
                }
            }
        }
        if want_pcm {
            pcm.extend_from_slice(&mono);
        }
    });
    let Ok(rate) = decoded else {
        return PassResult::default();
    };

    let audio = sig.and_then(|(s, t)| {
        Some(djpro_audio::AudioAnalysis {
            signature: s.finish().ok()?,
            timbre: t.and_then(|t| t.finish().ok()),
        })
    });
    let view = TrackView {
        pcm_mono: Some(&pcm),
        sample_rate: rate,
        ..TrackView::default()
    };
    PassResult {
        audio,
        bpm: wants.bpm.and_then(|m| m.analyze(&view).ok()),
        key: if wants.key {
            KeyModule
                .analyze(&view)
                .ok()
                .and_then(|s| s.into_iter().next())
        } else {
            None
        },
        loudness: meter.and_then(LoudnessMeter::finish),
        rate: Some(rate),
    }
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
    use std::{
        path::{Path, PathBuf},
        time::Instant,
    };

    use djpro_core::{ids::TrackId, jobs::CancelToken};

    use super::*;
    use crate::{bpm, energy, file_pipeline, key, workers};

    /// WAV estéreo de `seconds` s, com pulsos (para o BPM achar algo) e notas que mudam.
    fn write_wav(path: &Path, seed: u32, seconds: u32) {
        let (rate, channels) = (22_050_u32, 2_u16);
        let mut data = Vec::new();
        for i in 0..rate * seconds {
            let t = i as f32 / rate as f32;
            let hz = 150.0 + ((t * 2.0) as u32 * 37 + seed * 53) as f32 % 600.0;
            let beat = if (t * 2.0).fract() < 0.1 { 1.0 } else { 0.3 };
            for c in 0..channels {
                let v = ((std::f32::consts::TAU * hz * (1.0 + f32::from(c) * 0.01) * t).sin()
                    * 0.5
                    * beat
                    * 32767.0) as i16;
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        w.extend_from_slice(&(2 * channels).to_le_bytes());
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
    fn single_pass_equals_the_separate_processes() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), 3, 20);
        let module = bpm::module_for(70.0, 180.0, Vec::new(), &[]);
        let wants = Wants {
            signature: true,
            bpm: Some(&module),
            key: true,
            energy: true,
        };
        for (id, path) in &lib {
            let one = analyze(file_pipeline::load(*id, path), &wants);

            let old_audio = djpro_audio::analyze_file(path).unwrap();
            let got = one.audio.as_ref().unwrap();
            assert_eq!(got.signature, old_audio.signature);
            assert_eq!(got.timbre, old_audio.timbre);

            let old_bpm = bpm::analyze_loaded(&module, file_pipeline::load(*id, path)).unwrap();
            assert_eq!(one.bpm.as_ref().unwrap(), &old_bpm.0);

            let old_key = key::analyze_loaded(file_pipeline::load(*id, path)).unwrap();
            assert_eq!(one.key.as_ref().unwrap(), &old_key);

            let old_loud = energy::measure_loaded(file_pipeline::load(*id, path)).unwrap();
            assert_eq!(one.loudness.as_ref().unwrap(), &old_loud);
            assert!(one.rate.is_some());
        }
    }

    #[test]
    fn only_what_is_asked_is_computed_and_bad_files_do_not_panic() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), 1, 10);
        let (id, path) = &lib[0];
        let only_energy = analyze(
            file_pipeline::load(*id, path),
            &Wants {
                signature: false,
                bpm: None,
                key: false,
                energy: true,
            },
        );
        assert!(only_energy.loudness.is_some());
        assert!(
            only_energy.audio.is_none() && only_energy.bpm.is_none() && only_energy.key.is_none()
        );

        let all = Wants {
            signature: true,
            bpm: None,
            key: true,
            energy: true,
        };
        let missing = analyze(
            file_pipeline::load(TrackId(9), &dir.path().join("nada.wav")),
            &all,
        );
        assert!(missing.rate.is_none() && missing.audio.is_none() && missing.loudness.is_none());
    }

    /// Benchmark manual: 4 processos separados (um depois do outro, cada um com leitor e
    /// workers, como a fila faz hoje) × passada única.
    ///
    /// `cargo test -p djpro-app --release -- --ignored --nocapture bench_passada`
    ///
    /// Variáveis (só leitura): `DJPRO_BENCH_DIR` (pasta com músicas; sem ela, WAVs sintéticos) e
    /// `DJPRO_BENCH_COUNT` (arquivos por configuração, padrão 20). Cada configuração lê uma
    /// fatia diferente (disco a frio).
    #[test]
    #[ignore = "benchmark manual"]
    fn bench_passada() {
        let count: usize = std::env::var("DJPRO_BENCH_COUNT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(20);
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
            library(tmp.path(), (count * 2) as u32, 30)
                .into_iter()
                .map(|(_, p)| p)
                .collect()
        };
        files.sort();
        let count = count.min(files.len() / 2);
        assert!(count > 0, "poucos arquivos para 2 fatias");
        println!(
            "{count} arquivos por configuração, {} workers automáticos",
            workers::worker_count()
        );

        let module = bpm::module_for(70.0, 180.0, Vec::new(), &[]);
        let slice = |k: usize| -> Vec<(TrackId, PathBuf)> {
            files[k * count..(k + 1) * count]
                .iter()
                .zip(1..)
                .map(|(p, i)| (TrackId(i), p.clone()))
                .collect()
        };
        let mb = |items: &[(TrackId, PathBuf)]| -> u64 {
            items
                .iter()
                .filter_map(|(_, p)| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .sum::<u64>()
                >> 20
        };
        let cancel = CancelToken::default();
        let report = |name: &str, secs: f64, mb: u64| {
            println!(
                "{name:<34} {secs:7.2} s  {:6.2} faixas/s  {:6.1} MB/s lidos do disco",
                count as f64 / secs,
                mb as f64 / secs
            );
        };

        // 4 processos em sequência: a fatia é a mesma, então o 2º, 3º e 4º podem achar o arquivo
        // no cache do sistema; o tempo de disco fica favorável a eles (conservador).
        let mut items = slice(0);
        let plan = file_pipeline::plan(&mut items);
        let t = Instant::now();
        file_pipeline::run(
            &items,
            &cancel,
            plan.workers,
            plan.readers,
            "sep",
            |j| match j.data {
                Ok(Some(b)) => djpro_audio::analyze_bytes(b, Some("mp3")).is_ok(),
                _ => false,
            },
            |_, _| Ok(()),
        )
        .unwrap();
        file_pipeline::run(
            &items,
            &cancel,
            plan.workers,
            plan.readers,
            "sep",
            |j| bpm::analyze_loaded(&module, j).is_some(),
            |_, _| Ok(()),
        )
        .unwrap();
        file_pipeline::run(
            &items,
            &cancel,
            plan.workers,
            plan.readers,
            "sep",
            key::analyze_loaded,
            |_, _| Ok(()),
        )
        .unwrap();
        file_pipeline::run(
            &items,
            &cancel,
            plan.workers,
            plan.readers,
            "sep",
            energy::measure_loaded,
            |_, _| Ok(()),
        )
        .unwrap();
        report(
            "4 processos separados",
            t.elapsed().as_secs_f64(),
            mb(&items) * 4,
        );

        let mut items = slice(1);
        let plan = file_pipeline::plan(&mut items);
        let wants = Wants {
            signature: true,
            bpm: Some(&module),
            key: true,
            energy: true,
        };
        let t = Instant::now();
        file_pipeline::run(
            &items,
            &cancel,
            plan.workers,
            plan.readers,
            "pass",
            |j| analyze(j, &wants).rate,
            |_, _| Ok(()),
        )
        .unwrap();
        report("passada única", t.elapsed().as_secs_f64(), mb(&items));

        if let Ok(status) = std::fs::read_to_string("/proc/self/status")
            && let Some(l) = status.lines().find(|l| l.starts_with("VmHWM"))
        {
            println!("pico de memória do processo: {}", l.trim());
        }
    }
}
