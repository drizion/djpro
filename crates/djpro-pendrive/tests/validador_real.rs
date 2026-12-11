//! O validador estrito contra uma exportação **real** do Rekordbox. Só roda com
//! `DJPRO_PENDRIVE_BACKUP` (pasta que contém `PIONEER/` e `Contents/`); a cópia nunca vai para o
//! repositório. Critério de aceite da issue #105: o pendrive do Rekordbox passa sem erros.

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::io;
use std::path::PathBuf;

use djpro_pendrive::validate::{Volume, validate};

struct Disco(PathBuf);

impl Volume for Disco {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        std::fs::read(self.0.join(path))
    }
    fn size(&mut self, path: &str) -> Option<u64> {
        std::fs::metadata(self.0.join(path)).ok().map(|m| m.len())
    }
}

#[test]
fn pendrive_real_do_rekordbox_passa_sem_erros() {
    let Some(raiz) = std::env::var_os("DJPRO_PENDRIVE_BACKUP") else {
        println!("DJPRO_PENDRIVE_BACKUP não definida: teste ignorado");
        return;
    };
    let report = validate(&mut Disco(PathBuf::from(raiz)), None);
    println!("{}", report.render(Some(30)));
    assert!(
        report.is_ok(),
        "o validador reprovou um pendrive do Rekordbox"
    );
}
