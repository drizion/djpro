//! Compara dois `exportLibrary.db` (o do Rekordbox, de controle, e o do DJPro) e lista só o que
//! diverge: cabeçalho do SQLite, esquema, tabelas de referência e padrão de preenchimento.
//!
//! `cargo run -p djpro-pendrive --example comparar_onelibrary -- <controle.db> <djpro.db>`
//!
//! Só lê; nada é gravado. Sem aparelho na mão, toda diferença é pista, não prova (spec §14.2.8).
#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    reason = "ferramenta de diagnóstico"
)]

use djpro_pendrive::onelibrary::inspect;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(control), Some(ours)) = (args.next(), args.next()) else {
        println!("uso: comparar_onelibrary <controle.db> <djpro.db>");
        return;
    };
    let load = |p: &str| inspect::profile(&std::fs::read(p).unwrap()).unwrap();
    let (control, ours) = (load(&control), load(&ours));
    let diffs = inspect::compare(&control, &ours);
    if diffs.is_empty() {
        println!("nenhuma diferença estrutural");
    }
    for d in &diffs {
        println!(
            "{}\n    Rekordbox: {}\n    DJPro:     {}",
            d.field, d.control, d.ours
        );
    }
    println!("{} diferença(s)", diffs.len());
}
