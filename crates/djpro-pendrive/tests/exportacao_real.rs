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
        let rate = 8000_u32;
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
