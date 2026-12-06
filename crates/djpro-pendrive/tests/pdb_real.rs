//! `export.pdb` de uma exportação **real** do Rekordbox. Só roda com `DJPRO_PENDRIVE_BACKUP`
//! (pasta que contém `PIONEER/`); a cópia nunca vai para o repositório.

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::path::PathBuf;

use djpro_pendrive::pdb::file::{FileBuilder, PdbFile};

fn real() -> Option<Vec<u8>> {
    let raiz = std::env::var_os("DJPRO_PENDRIVE_BACKUP")?;
    Some(std::fs::read(PathBuf::from(raiz).join("PIONEER/rekordbox/export.pdb")).unwrap())
}

#[test]
fn le_o_export_pdb_real_e_remonta_com_as_mesmas_linhas() {
    let Some(bytes) = real() else {
        println!("DJPRO_PENDRIVE_BACKUP não definida: teste ignorado");
        return;
    };
    let lido = PdbFile::parse(&bytes).unwrap();
    for t in &lido.tables {
        println!("tipo {:>2}: {:>5} linhas", t.page_type, t.rows.len());
    }

    // Remontar com o nosso escritor e ler de novo: as linhas têm de ser as mesmas.
    let mut b = FileBuilder::default();
    for t in &lido.tables {
        b.add_table(t.page_type, &t.rows, |_: &mut [u8], _| {});
    }
    let remontado = PdbFile::parse(&b.finish()).unwrap();
    assert_eq!(remontado.tables.len(), lido.tables.len());
    for (a, b) in lido.tables.iter().zip(&remontado.tables) {
        assert_eq!(a.page_type, b.page_type);
        assert_eq!(a.rows.len(), b.rows.len(), "tabela {}", a.page_type);
        for (x, y) in a.rows.iter().zip(&b.rows) {
            assert_eq!(&y[..x.len().min(y.len())], &x[..x.len().min(y.len())]);
        }
    }
}

#[test]
fn linhas_tipadas_do_export_real_codificam_e_leem_de_novo() {
    use djpro_pendrive::pdb::rows::*;
    let Some(bytes) = real() else {
        return;
    };
    let lido = PdbFile::parse(&bytes).unwrap();
    let rows = |t: u32| &lido.table(t).unwrap().rows;

    for r in rows(table::TRACKS) {
        let t = decode_track(r).unwrap();
        assert_eq!(decode_track(&encode_track(&t)).unwrap(), t);
    }
    for r in rows(table::ARTISTS) {
        let a = decode_artist(r).unwrap();
        assert_eq!(decode_artist(&encode_artist(&a)).unwrap(), a);
    }
    for r in rows(table::ALBUMS) {
        let a = decode_album(r).unwrap();
        assert_eq!(decode_album(&encode_album(&a)).unwrap(), a);
    }
    for t in [table::GENRES, table::ARTWORK] {
        for r in rows(t) {
            let n = decode_named(r).unwrap();
            assert_eq!(decode_named(&encode_named(&n)).unwrap(), n);
        }
    }
    for r in rows(table::KEYS) {
        let k = decode_key(r).unwrap();
        assert_eq!(decode_key(&encode_key(&k)).unwrap(), k);
    }
    for r in rows(table::COLORS) {
        let c = decode_color(r).unwrap();
        assert_eq!(decode_color(&encode_color(&c)).unwrap(), c);
    }
    for r in rows(table::PLAYLIST_TREE) {
        let n = decode_playlist_node(r).unwrap();
        assert_eq!(decode_playlist_node(&encode_playlist_node(&n)).unwrap(), n);
    }
    for r in rows(table::PLAYLIST_ENTRIES) {
        let e = decode_playlist_entry(r).unwrap();
        assert_eq!(decode_playlist_entry(&encode_playlist_entry(e)).unwrap(), e);
    }
    let p = decode_property(&rows(table::PROPERTY)[0]).unwrap();
    println!("{p:?}");
    assert_eq!(decode_property(&encode_property(&p).unwrap()).unwrap(), p);
    let faixas = rows(table::TRACKS);
    println!("{:?}", decode_track(&faixas[0]).unwrap());
    assert_eq!(p.contents as usize, faixas.len());
}

#[test]
fn biblioteca_real_reconstruida_pelo_djpro_tem_o_mesmo_conteudo() {
    use djpro_pendrive::pdb::library::{build_export_pdb, read_export_pdb};
    let Some(bytes) = real() else {
        return;
    };
    let original = read_export_pdb(&bytes).unwrap().to_export_library();
    let remontado = build_export_pdb(&original).unwrap();
    let relido = read_export_pdb(&remontado).unwrap().to_export_library();
    println!(
        "{} faixas, {} playlists; original {} bytes, remontado {} bytes",
        original.tracks.len(),
        original.playlists.len(),
        bytes.len(),
        remontado.len()
    );
    assert_eq!(relido, original);
}
