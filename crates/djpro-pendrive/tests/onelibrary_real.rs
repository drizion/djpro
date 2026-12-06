//! `exportLibrary.db` de uma exportação **real**. Só roda com `DJPRO_PENDRIVE_BACKUP`.

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::path::PathBuf;

use djpro_pendrive::onelibrary::{key, sqlcipher};

fn real() -> Option<Vec<u8>> {
    let raiz = std::env::var_os("DJPRO_PENDRIVE_BACKUP")?;
    Some(std::fs::read(PathBuf::from(raiz).join("PIONEER/rekordbox/exportLibrary.db")).unwrap())
}

#[test]
fn decifra_o_export_library_real_e_cifra_de_volta_igual_ao_que_o_sqlcipher_le() {
    let Some(bytes) = real() else {
        println!("DJPRO_PENDRIVE_BACKUP não definida: teste ignorado");
        return;
    };
    let senha = key::passphrase().unwrap();
    let (plain, falhas) = sqlcipher::decrypt_image(&bytes, senha.as_bytes()).unwrap();
    println!("{} páginas, {falhas} com HMAC inválido", plain.len() / 4096);
    assert!(sqlcipher::is_plain_sqlite(&plain));
    assert_eq!(plain[20], 80, "reserva de 80 bytes por página");

    // Cifrar de novo (sal da cópia, IV novos) e decifrar tem de devolver o mesmo conteúdo. A
    // reserva de cada página (IV + HMAC) muda de propósito, então só o conteúdo é comparado.
    let sal: [u8; 16] = bytes[..16].try_into().unwrap();
    let nova =
        sqlcipher::encrypt_image(&plain, senha.as_bytes(), &sal, sqlcipher::random_iv).unwrap();
    let (de_volta, falhas) = sqlcipher::decrypt_image(&nova, senha.as_bytes()).unwrap();
    assert_eq!(falhas, 0);
    assert_eq!(de_volta.len(), plain.len());
    let iguais = de_volta
        .chunks(4096)
        .zip(plain.chunks(4096))
        .all(|(a, b)| a[..4016] == b[..4016]);
    assert!(iguais, "conteúdo das páginas mudou na volta");
}

/// A prova mais forte de que `encrypt_image` fala o mesmo `SQLCipher` do Rekordbox: cifrar a
/// imagem decifrada com o sal e os IVs do arquivo original tem de reproduzir **cada byte** dele
/// (texto cifrado e HMAC de todas as páginas).
#[test]
fn cifrar_reproduz_byte_a_byte_o_arquivo_real() {
    let Some(bytes) = real() else {
        return;
    };
    let senha = key::passphrase().unwrap();
    let (plain, _) = sqlcipher::decrypt_image(&bytes, senha.as_bytes()).unwrap();
    let sal: [u8; 16] = bytes[..16].try_into().unwrap();
    let ivs: Vec<[u8; 16]> = bytes
        .chunks(4096)
        .filter(|p| p.iter().any(|&b| b != 0))
        .map(|p| p[4016..4032].try_into().unwrap())
        .collect();
    let mut n = 0;
    let nova = sqlcipher::encrypt_image(&plain, senha.as_bytes(), &sal, |iv| {
        *iv = ivs[n];
        n += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(nova.len(), bytes.len());
    let diferentes = nova
        .chunks(4096)
        .zip(bytes.chunks(4096))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    assert!(
        diferentes.is_empty(),
        "páginas diferentes do original: {diferentes:?}"
    );
}

#[test]
fn le_o_export_library_real_e_confere_as_tabelas_de_referencia() {
    use djpro_pendrive::onelibrary::db::read_plain_image;
    let Some(bytes) = real() else {
        return;
    };
    let senha = key::passphrase().unwrap();
    let (plain, _) = sqlcipher::decrypt_image(&bytes, senha.as_bytes()).unwrap();
    // Só o arquivo principal: o `-wal` ao lado (com as últimas mudanças do Rekordbox) é ignorado.
    let lib = read_plain_image(plain).unwrap();
    println!(
        "{:?}: {} faixas, {} playlists; {} cues",
        lib.device_name,
        lib.tracks.len(),
        lib.playlists.len(),
        lib.tracks.iter().map(|t| t.cues.len()).sum::<usize>()
    );
    assert_eq!(lib.tracks.len(), 1627);
    assert!(lib.tracks.iter().all(|t| !t.file_path.is_empty()));
}

/// Tabelas fixas: o que o DJPro grava é idêntico ao do Rekordbox (menus, cores, tons) ou, no
/// caso do que o DJ personaliza (categorias, ordenações), cobre os mesmos itens.
#[test]
fn tabelas_de_referencia_batem_com_o_banco_real() {
    use djpro_pendrive::model::ExportLibrary;
    use djpro_pendrive::onelibrary::db::build_plain_image;
    use rusqlite::Connection;
    use std::io::Cursor;

    let Some(bytes) = real() else {
        return;
    };
    let senha = key::passphrase().unwrap();
    let (mut real_plain, _) = sqlcipher::decrypt_image(&bytes, senha.as_bytes()).unwrap();
    real_plain[18] = 1;
    real_plain[19] = 1;
    let nossa = build_plain_image(&ExportLibrary {
        device_name: "X".into(),
        created_date: "2026-12-06".into(),
        master_db_id: 1,
        tracks: vec![],
        playlists: vec![],
    })
    .unwrap();
    let abrir = |img: &[u8]| {
        let mut c = Connection::open_in_memory().unwrap();
        c.deserialize_read_exact(rusqlite::MAIN_DB, Cursor::new(img), img.len(), true)
            .unwrap();
        c
    };
    let (a, b) = (abrir(&real_plain), abrir(&nossa));
    let linhas = |c: &Connection, sql: &str| -> Vec<String> {
        c.prepare(sql)
            .unwrap()
            .query_map([], |r| {
                let n = r.as_ref().column_count();
                Ok((0..n)
                    .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    for sql in [
        "SELECT * FROM menuItem ORDER BY 1",
        "SELECT * FROM color ORDER BY 1",
        "SELECT * FROM key ORDER BY 1",
        "SELECT category_id, menuItem_id FROM category ORDER BY 1",
        "SELECT sort_id, menuItem_id FROM sort ORDER BY 1",
        "SELECT type, name, sql FROM sqlite_master ORDER BY name",
    ] {
        assert_eq!(linhas(&a, sql), linhas(&b, sql), "{sql}");
    }
}
