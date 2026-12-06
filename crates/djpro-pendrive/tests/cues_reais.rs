//! Cues de uma exportação real: toda lista `PCOB`/`PCO2` lida e remontada tem de sair
//! idêntica. Só roda com `DJPRO_PENDRIVE_BACKUP` (veja `exportacao_real.rs`).

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::path::{Path, PathBuf};

use djpro_pendrive::anlz::AnlzFile;
use djpro_pendrive::cues::{ExtendedCueList, LegacyCueList};

fn anlz(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            anlz(&p, out);
        } else if p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("ANLZ"))
        {
            out.push(p);
        }
    }
}

#[test]
fn listas_de_cue_reais_remontam_identicas() {
    let Some(raiz) = std::env::var_os("DJPRO_PENDRIVE_BACKUP") else {
        println!("DJPRO_PENDRIVE_BACKUP não definida: teste ignorado");
        return;
    };
    let mut arquivos = Vec::new();
    anlz(&PathBuf::from(raiz).join("PIONEER/USBANLZ"), &mut arquivos);

    let (mut listas, mut com_cues, mut cues) = (0, 0, 0);
    let mut diferentes: Vec<String> = Vec::new();
    for f in &arquivos {
        let a = AnlzFile::parse(&std::fs::read(f).unwrap()).unwrap();
        for s in &a.sections {
            let (remontada, n) = match &s.fourcc {
                b"PCOB" => {
                    let l = LegacyCueList::from_section(s).unwrap();
                    (l.to_section(), l.cues.len())
                }
                b"PCO2" => {
                    let l = ExtendedCueList::from_section(s).unwrap();
                    (l.to_section(), l.cues.len())
                }
                _ => continue,
            };
            listas += 1;
            cues += n;
            com_cues += usize::from(n > 0);
            if &remontada != s {
                // Primeiro byte do payload que difere, para achar o campo mal entendido.
                let pos = s
                    .payload
                    .iter()
                    .zip(&remontada.payload)
                    .position(|(x, y)| x != y);
                diferentes.push(format!(
                    "{} {} cabeçalho_igual={} tam {} -> {} primeiro_byte_diferente={pos:?}",
                    f.display(),
                    s.name(),
                    s.header_extra == remontada.header_extra,
                    s.payload.len(),
                    remontada.payload.len()
                ));
            }
        }
    }
    println!(
        "{listas} listas ({com_cues} com cues, {cues} cues no total); {} diferentes",
        diferentes.len()
    );
    for d in diferentes.iter().take(5) {
        println!("{d}");
    }
    assert!(diferentes.is_empty(), "listas que não remontam idênticas");
}
