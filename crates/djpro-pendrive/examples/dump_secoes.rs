//! Lista as seções dos ANLZ de uma exportação real (agrupadas por extensão e conjunto).
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use djpro_pendrive::anlz::AnlzFile;

fn varre(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            varre(&p, out);
        } else if p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("ANLZ"))
        {
            out.push(p);
        }
    }
}

fn hex(b: &[u8]) -> String {
    use std::fmt::Write;
    b.iter().fold(String::new(), |mut acc, x| {
        let _ = write!(acc, "{x:02x}");
        acc
    })
}

fn main() {
    let raiz = std::env::args().nth(1).expect("pasta USBANLZ");
    if Path::new(&raiz).is_file() {
        let a = AnlzFile::parse(&std::fs::read(&raiz).unwrap()).unwrap();
        for s in &a.sections {
            println!(
                "{} cab={} carga={} | {} | {}",
                s.name(),
                hex(&s.header_extra),
                s.payload.len(),
                hex(&s.payload[..s.payload.len().min(24)]),
                hex(&s.payload[s.payload.len().saturating_sub(8)..])
            );
        }
        return;
    }
    let mut arqs = Vec::new();
    varre(Path::new(&raiz), &mut arqs);
    let mut grupos: BTreeMap<String, (usize, PathBuf)> = BTreeMap::new();
    for f in &arqs {
        let a = AnlzFile::parse(&std::fs::read(f).unwrap()).unwrap();
        let ext = f
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string();
        let conj: Vec<String> = a
            .sections
            .iter()
            .map(djpro_pendrive::anlz::Section::name)
            .collect();
        let e = grupos
            .entry(format!("{ext}: {}", conj.join(" ")))
            .or_insert((0, f.clone()));
        e.0 += 1;
    }
    for (k, (n, amostra)) in &grupos {
        println!("{n:5}  {k}\n       ex.: {}", amostra.display());
    }
}
