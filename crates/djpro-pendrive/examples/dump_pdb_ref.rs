//! Despeja tabelas de referência e amostras de um `export.pdb`.
#![allow(clippy::print_stdout, clippy::unwrap_used)]
use djpro_pendrive::pdb::file::PdbFile;
use djpro_pendrive::pdb::rows::{
    decode_color, decode_key, decode_named, decode_playlist_node, table,
};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let f = PdbFile::parse(&std::fs::read(path).unwrap()).unwrap();
    for r in &f.table(table::KEYS).unwrap().rows {
        println!("{:?}", decode_key(r).unwrap());
    }
    for r in &f.table(table::COLORS).unwrap().rows {
        println!("{:?}", decode_color(r).unwrap());
    }
    for r in f.table(table::GENRES).unwrap().rows.iter().take(5) {
        println!("{:?}", decode_named(r).unwrap());
    }
    for r in f.table(table::ARTWORK).unwrap().rows.iter().take(3) {
        println!("{:?}", decode_named(r).unwrap());
    }
    for r in &f.table(table::PLAYLIST_TREE).unwrap().rows {
        println!("{:?}", decode_playlist_node(r).unwrap());
    }
}
