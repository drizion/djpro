//! Conferência contra uma exportação **real** do Rekordbox (cópia de um pendrive).
//!
//! Só roda se `DJPRO_PENDRIVE_BACKUP` apontar para a pasta que contém `PIONEER/`; sem ela o
//! teste passa sem fazer nada. A cópia nunca vai para o repositório.

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::path::{Path, PathBuf};

use djpro_pendrive::{analysis_path, anlz::AnlzFile};

fn arquivos_anlz(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            arquivos_anlz(&p, out);
        } else if p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("ANLZ"))
        {
            out.push(p);
        }
    }
}

#[test]
fn anlz_reais_remontam_identicos_e_a_pasta_confere() {
    let Some(raiz) = std::env::var_os("DJPRO_PENDRIVE_BACKUP") else {
        println!("DJPRO_PENDRIVE_BACKUP não definida: teste ignorado");
        return;
    };
    let usbanlz = PathBuf::from(raiz).join("PIONEER/USBANLZ");
    let mut arquivos = Vec::new();
    arquivos_anlz(&usbanlz, &mut arquivos);
    assert!(!arquivos.is_empty(), "nenhum ANLZ em {}", usbanlz.display());

    let (mut remontados, mut com_grade, mut pasta_certa, mut com_ppth) = (0, 0, 0, 0);
    for f in &arquivos {
        let bytes = std::fs::read(f).unwrap();
        let anlz = AnlzFile::parse(&bytes).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        assert_eq!(
            anlz.build(),
            bytes,
            "não remontou idêntico: {}",
            f.display()
        );
        remontados += 1;

        if anlz.beat_grid().unwrap().is_some() {
            com_grade += 1;
        }
        if let Some(audio) = anlz.audio_path().unwrap() {
            com_ppth += 1;
            let esperado = analysis_path::analysis_dir("PIONEER", &audio);
            let pasta = f.parent().unwrap().to_string_lossy().replace('\\', "/");
            if pasta.ends_with(&esperado) {
                pasta_certa += 1;
            }
        }
    }
    println!(
        "{remontados} arquivos remontados idênticos; {com_grade} com grade; \
         {com_ppth} com PPTH, {pasta_certa} na pasta calculada"
    );
    assert_eq!(
        com_ppth, pasta_certa,
        "pasta diferente da calculada pelo hash"
    );
}

/// Monta, para cada faixa real, os três arquivos com o DJPro (grade e cues reais, ondas de um sinal
/// sintético do mesmo tamanho) e confere que a estrutura é a do Rekordbox: mesma ordem de seções,
/// mesmos cabeçalhos e mesmos tamanhos de carga.
#[test]
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn arquivos_montados_pelo_djpro_tem_a_estrutura_dos_reais() {
    use djpro_pendrive::{
        analysis::{AnalysisFiles, TrackAnalysis},
        anlz::Section,
        cues::ExtendedCueList,
        waveform::WaveformBuilder,
    };

    let Some(raiz) = std::env::var_os("DJPRO_PENDRIVE_BACKUP") else {
        println!("DJPRO_PENDRIVE_BACKUP não definida: teste ignorado");
        return;
    };
    let usbanlz = PathBuf::from(raiz).join("PIONEER/USBANLZ");
    let mut arquivos = Vec::new();
    arquivos_anlz(&usbanlz, &mut arquivos);
    arquivos.retain(|f| f.extension().is_some_and(|e| e == "DAT"));
    arquivos.sort();

    let mut conferidas = 0;
    // Faixas com cues (as que exercitam a distribuição entre seções) e uma amostra das demais.
    let tem_cues = |dat: &Path| {
        let ext = AnlzFile::parse(&std::fs::read(dat.with_extension("EXT")).unwrap()).unwrap();
        ext.sections
            .iter()
            .any(|s| &s.fourcc == b"PCO2" && !s.payload.is_empty())
    };
    let escolhidas: Vec<&PathBuf> = arquivos
        .iter()
        .enumerate()
        .filter(|(i, f)| i % 80 == 0 || tem_cues(f))
        .map(|(_, f)| f)
        .collect();
    for dat_path in escolhidas {
        let le = |ext: &str| {
            let bytes = std::fs::read(dat_path.with_extension(ext)).unwrap();
            AnlzFile::parse(&bytes).unwrap()
        };
        let dat = AnlzFile::parse(&std::fs::read(dat_path).unwrap()).unwrap();
        let (ext, ex2) = (le("EXT"), le("2EX"));

        let n = {
            let pwv3 = ext.section(b"PWV3").unwrap();
            usize::try_from(u32::from_be_bytes(
                pwv3.header_extra[4..8].try_into().unwrap(),
            ))
            .unwrap()
        };
        let rate = 15000_u32; // divisível por 150: o PWV3 tem um byte por 1/150 s exato
        let frames = (n - 1) * rate as usize / 150 + 2;
        let mut b = WaveformBuilder::new(rate).unwrap();
        let sinal: Vec<f32> = (0..frames)
            .map(|i| 0.5 * (i as f32 * 0.05).sin() * ((i / 20000 % 3) as f32 / 2.0 + 0.2))
            .collect();
        b.push(&sinal);
        let ondas = b.finish().unwrap();
        assert_eq!(ondas.detail_len(), n, "{}", dat_path.display());

        let mut cues = Vec::new();
        for s in ext.sections.iter().filter(|s| &s.fourcc == b"PCO2") {
            cues.extend(ExtendedCueList::from_section(s).unwrap().cues);
        }
        let grade = dat.beat_grid().unwrap().unwrap();
        let audio = dat.audio_path().unwrap().unwrap();
        let feito = AnalysisFiles::build(&TrackAnalysis {
            audio_path: &audio,
            grid: &grade,
            cues: &cues,
            waveforms: &ondas,
            mp3_samples: None,
        });

        for (real, novo) in [(&dat, &feito.dat), (&ext, &feito.ext), (&ex2, &feito.ex2)] {
            // Seções que o DJPro ainda não gera.
            let reais: Vec<&Section> = real
                .sections
                .iter()
                .filter(|s| !matches!(&s.fourcc, b"PQT2" | b"PSSI" | b"PVB2" | b"PVDI"))
                .collect();
            let nomes = |v: &[&Section]| v.iter().map(|s| s.name()).collect::<Vec<_>>();
            let novos: Vec<&Section> = novo.sections.iter().collect();
            assert_eq!(nomes(&reais), nomes(&novos), "{}", dat_path.display());
            for (r, m) in reais.iter().zip(&novos) {
                let nome = r.name();
                assert_eq!(r.header_extra.len(), m.header_extra.len(), "{nome}");
                match nome.as_str() {
                    "PCO2" => {
                        let ordem = |s: &Section| {
                            ExtendedCueList::from_section(s)
                                .unwrap()
                                .cues
                                .iter()
                                .map(|c| (c.slot, c.start_ms))
                                .collect::<Vec<_>>()
                        };
                        assert_eq!(ordem(r), ordem(m), "{nome} {}", dat_path.display());
                        assert_eq!(r, m, "{nome}");
                    }
                    "PPTH" | "PQTZ" => assert_eq!(r, m, "{nome}"),
                    "PVBR" | "PCOB" => assert_eq!(r.header_extra, m.header_extra, "{nome}"),
                    _ => {
                        assert_eq!(
                            r.payload.len(),
                            m.payload.len(),
                            "{nome} {}",
                            dat_path.display()
                        );
                        // Cabeçalho igual, salvo a contagem que depende da duração (já igual aqui).
                        assert_eq!(r.header_extra, m.header_extra, "{nome}");
                    }
                }
            }
        }
        conferidas += 1;
    }
    println!("{conferidas} faixas montadas pelo DJPro com a estrutura dos arquivos reais");
    assert!(conferidas > 0);
}

/// A grade de andamento fixo do DJPro reproduz as 1612 grades reais de andamento fixo: mesma
/// primeira batida (dentro do primeiro período), mesmos instantes com no máximo 2 ms de diferença (o ajuste do BPM a partir dos extremos tem ruído).
#[test]
#[allow(clippy::cast_precision_loss)]
fn grade_constante_reproduz_as_grades_reais() {
    use djpro_pendrive::anlz::BeatGrid;

    let Some(raiz) = std::env::var_os("DJPRO_PENDRIVE_BACKUP") else {
        println!("DJPRO_PENDRIVE_BACKUP não definida: teste ignorado");
        return;
    };
    let usbanlz = PathBuf::from(raiz).join("PIONEER/USBANLZ");
    let mut arquivos = Vec::new();
    arquivos_anlz(&usbanlz, &mut arquivos);

    let (mut conferidas, mut maior_erro, mut diferenca_de_contagem) = (0, 0_i64, 0_i64);
    for f in arquivos
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "DAT"))
    {
        let dat = AnlzFile::parse(&std::fs::read(f).unwrap()).unwrap();
        let Some(real) = dat.beat_grid().unwrap() else {
            continue;
        };
        let tempo = real.beats.first().map_or(0, |b| b.tempo_x100);
        if real.beats.len() < 8 || real.beats.iter().any(|b| b.tempo_x100 != tempo) {
            continue;
        }
        let primeira = real.beats[0].time_ms;
        if primeira <= 1 {
            // Batida na borda de 0 ms: o ruído do ajuste do BPM decide se ela entra.
            continue;
        }
        let ultima = real.beats[real.beats.len() - 1].time_ms;
        // Âncora: o primeiro tempo 1 da grade real (a primeira batida pode ser 2, 3 ou 4).
        let Some(tempo_um) = real.beats.iter().find(|b| b.number == 1) else {
            continue;
        };
        // BPM exato ajustado entre a primeira e a última batida (o gravado tem só duas casas).
        let ultimo_numero = real.beats.len() - 1;
        let bpm = 60_000.0 * ultimo_numero as f64 / f64::from(ultima - primeira);
        let nosso = BeatGrid::constant(bpm, f64::from(tempo_um.time_ms), ultima + 1);
        // O ajuste do BPM tem ruído de ±0,5 ms: a batida de cada ponta pode entrar ou sair.
        // Casa cada batida real com a nossa mais próxima no tempo, exceto as das pontas.
        let miolo = &real.beats[1..real.beats.len() - 1];
        for b in miolo {
            let a = nosso
                .beats
                .iter()
                .min_by_key(|a| a.time_ms.abs_diff(b.time_ms))
                .unwrap();
            let erro = i64::from(a.time_ms.abs_diff(b.time_ms));
            maior_erro = maior_erro.max(erro);
            assert_eq!(a.number, b.number, "{}", f.display());
        }
        diferenca_de_contagem += i64::from(nosso.beats.len() != real.beats.len());
        conferidas += 1;
    }
    println!(
        "{conferidas} grades de andamento fixo; maior diferença de instante {maior_erro} ms; \n         {diferenca_de_contagem} com uma batida a mais ou a menos na ponta"
    );
    assert!(conferidas > 1000);
    assert!(maior_erro <= 2, "diferença de {maior_erro} ms");
    assert!(
        diferenca_de_contagem * 50 < conferidas,
        "{diferenca_de_contagem} contagens diferentes"
    );
}
