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
