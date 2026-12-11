//! Ida e volta do pacote com arquivos e banco reais em pasta temporária.

#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

use std::path::Path;

use djpro_core::{
    jobs::{CancelToken, NoProgress},
    workspace::Workspace,
};
use djpro_db::{manifest, manual_playlists};
use djpro_package::{ExportOptions, Package, Variant, apply, export, extract_audio};
use rusqlite::{Connection, params};

fn no_fp(_: &[u32], _: &[u32]) -> f32 {
    0.0
}

/// Cria uma pasta com 2 "músicas" e as registra no banco como o escaneamento faria.
fn library(root: &Path, with_signature: bool) -> Connection {
    std::fs::create_dir_all(root.join("house")).unwrap();
    std::fs::write(root.join("house/x.mp3"), b"conteudo-x").unwrap();
    std::fs::write(root.join("y.mp3"), b"conteudo-yy").unwrap();
    let c = djpro_db::open_in_memory().unwrap();
    c.execute(
        "INSERT INTO source (id, root_path) VALUES (1, ?1)",
        [root.to_string_lossy().replace('\\', "/")],
    )
    .unwrap();
    for (id, rel, size, hash) in [(1, "house/x.mp3", 10, "hx"), (2, "y.mp3", 11, "hy")] {
        c.execute(
            "INSERT INTO track (id, source_id, rel_path, format, created_at, updated_at, file_size)
             VALUES (?1, 1, ?2, 'mp3', 0, 0, ?3)",
            params![id, rel, size],
        )
        .unwrap();
        if with_signature {
            c.execute(
                "INSERT INTO track_signature (track_id, module_version, audio_hash, computed_at)
                 VALUES (?1, 'v', ?2, 0)",
                params![id, hash],
            )
            .unwrap();
        }
    }
    c
}

fn config() -> djpro_core::workspace::WorkspaceConfig {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = Workspace::create(dir.path().join("a.djpro"), "Meu set").unwrap();
    ws.add_source(dir.path());
    ws.config
}

fn opts(variant: Variant) -> ExportOptions {
    ExportOptions {
        variant,
        now: 100,
        app_version: "test".into(),
    }
}

#[test]
fn completo_leva_musicas_analises_e_playlists_para_outra_biblioteca() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = library(&tmp.path().join("pc-velho/Musicas"), true);
    a.execute(
        "UPDATE track SET title = 'Faixa X', bpm = 124 WHERE id = 1",
        [],
    )
    .unwrap();
    let (pl, _) = manual_playlists::create(&mut a, "Abertura", None, false, 1).unwrap();
    manual_playlists::add_tracks(&mut a, pl, &[2, 1], 2).unwrap();

    let pack = tmp.path().join("set.djpropack");
    let h = export(
        &a,
        &config(),
        &pack,
        &opts(Variant::Full),
        &CancelToken::default(),
        &NoProgress,
    )
    .unwrap();
    assert_eq!((h.tracks, h.audio.len(), h.audio_bytes()), (2, 2, 21));
    assert_eq!(h.sources[0].name, "Musicas");
    assert!(!tmp.path().join("set.djpropack.part").exists());
    // Nunca sobrescreve.
    assert!(matches!(
        export(
            &a,
            &config(),
            &pack,
            &opts(Variant::Full),
            &CancelToken::default(),
            &NoProgress
        ),
        Err(djpro_package::Error::Exists(_))
    ));

    let pkg = Package::open(&pack).unwrap();
    assert_eq!(pkg.header, h);
    // Um arquivo de outro conteúdo ocupa o nome de uma música: ela ganha (2) e o outro fica.
    let busy = tmp.path().join("ocupado");
    std::fs::create_dir_all(busy.join("Musicas")).unwrap();
    std::fs::write(busy.join("Musicas/y.mp3"), b"outro").unwrap();
    let r = extract_audio(&pkg, &busy, &CancelToken::default(), &NoProgress).unwrap();
    assert_eq!((r.written, r.reused, r.renamed), (2, 0, 1));
    assert_eq!(std::fs::read(busy.join("Musicas/y.mp3")).unwrap(), b"outro");
    assert_eq!(
        std::fs::read(busy.join("Musicas/y (2).mp3")).unwrap(),
        b"conteudo-yy"
    );

    let dest = tmp.path().join("pc-novo");
    let r = extract_audio(&pkg, &dest, &CancelToken::default(), &NoProgress).unwrap();
    assert_eq!((r.written, r.reused, r.renamed), (2, 0, 0));
    assert_eq!(
        std::fs::read(dest.join("Musicas/house/x.mp3")).unwrap(),
        b"conteudo-x"
    );
    // Refazer não copia de novo.
    let again = extract_audio(&pkg, &dest, &CancelToken::default(), &NoProgress).unwrap();
    assert_eq!((again.written, again.reused), (0, 2));

    // Biblioteca nova (sem assinatura: o casamento vem dos arquivos colocados).
    let mut b = library(&dest.join("Musicas"), false);
    let applied = apply(&mut b, &pkg, &r.placed, &no_fp, false, 200).unwrap();
    assert_eq!(applied.unmatched, 0);
    assert_eq!(applied.playlists.created, 1);
    assert_eq!(applied.playlists.tracks_added, 2);
    let title: String = b
        .query_row(
            "SELECT title FROM track WHERE rel_path = 'house/x.mp3'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(title, "Faixa X");
}

#[test]
fn so_analises_casa_pela_assinatura_e_avisa_o_que_falta() {
    let tmp = tempfile::tempdir().unwrap();
    let a = library(&tmp.path().join("velho"), true);
    a.execute("UPDATE track SET title = 'Faixa Y' WHERE id = 2", [])
        .unwrap();
    let pack = tmp.path().join("leve.djpropack");
    let h = export(
        &a,
        &config(),
        &pack,
        &opts(Variant::Analyses),
        &CancelToken::default(),
        &NoProgress,
    )
    .unwrap();
    assert!(h.audio.is_empty());
    let size = std::fs::metadata(&pack).unwrap().len();
    assert!(size < 20_000, "pacote leve: {size} bytes");

    // Computador novo tem só a faixa Y (mesmo áudio = mesmo hash).
    let mut b = library(&tmp.path().join("novo"), true);
    b.execute("DELETE FROM track WHERE id = 1", []).unwrap();
    let pkg = Package::open(&pack).unwrap();
    let applied = apply(&mut b, &pkg, &[], &no_fp, false, 5).unwrap();
    assert_eq!(applied.unmatched, 1);
    let t: String = b
        .query_row("SELECT title FROM track WHERE id = 2", [], |r| r.get(0))
        .unwrap();
    assert_eq!(t, "Faixa Y");
    let _ = manifest::FORMAT;
}

#[test]
fn cancelar_nao_deixa_arquivo_e_arquivo_alheio_nao_abre() {
    let tmp = tempfile::tempdir().unwrap();
    let a = library(&tmp.path().join("m"), true);
    let cancel = CancelToken::default();
    cancel.cancel();
    let pack = tmp.path().join("c.djpropack");
    let r = export(
        &a,
        &config(),
        &pack,
        &opts(Variant::Full),
        &cancel,
        &NoProgress,
    );
    assert!(matches!(r, Err(djpro_package::Error::Canceled)));
    assert!(!pack.exists() && !tmp.path().join("c.djpropack.part").exists());

    let fake = tmp.path().join("nao.djpropack");
    std::fs::write(&fake, b"isto nao e um zip").unwrap();
    assert!(matches!(
        Package::open(&fake),
        Err(djpro_package::Error::NotAPackage)
    ));
}

#[test]
fn nomes_maliciosos_no_cabecalho_nao_saem_da_pasta_de_destino() {
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let pack = tmp.path().join("mal.djpropack");
    let f = std::fs::File::create(&pack).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let o = zip::write::SimpleFileOptions::default();
    let mani = manifest::Manifest {
        format: manifest::FORMAT.into(),
        version: 1,
        created_at: 0,
        tracks: vec![],
    };
    let mut e = manifest::to_json(&mani).unwrap();
    // Uma entrada falsa no manifesto para o índice 0 ser válido.
    e = e.replace("\"tracks\":[]", "\"tracks\":[{\"name\":\"a\",\"audio_hash\":null,\"file_hash\":null,\"fingerprint\":null,\"duration_ms\":null}]");
    z.start_file("manifesto.json", o).unwrap();
    z.write_all(e.as_bytes()).unwrap();
    z.start_file("playlists.json", o).unwrap();
    z.write_all(b"[]").unwrap();
    z.start_file("workspace.toml", o).unwrap();
    z.write_all(toml::to_string(&config()).unwrap().as_bytes())
        .unwrap();
    z.start_file("audio/000000-escapou.mp3", o).unwrap();
    z.write_all(b"abc").unwrap();
    let header = serde_json::json!({
        "format":"djpro-package","version":1,"created_at":0,"app_version":"x","variant":"full",
        "workspace_name":"m","tracks":1,"without_signature":0,"playlists":0,"sources":[],
        "audio":[{"entry":0,"source":"../../fora","rel_path":"../../../escapou.mp3","size":3}]
    });
    z.start_file("pacote.json", o).unwrap();
    z.write_all(header.to_string().as_bytes()).unwrap();
    z.finish().unwrap();

    let pkg = Package::open(&pack).unwrap();
    let dest = tmp.path().join("dentro/destino");
    let r = extract_audio(&pkg, &dest, &CancelToken::default(), &NoProgress).unwrap();
    assert!(
        r.placed[0].path.starts_with(&dest),
        "{:?}",
        r.placed[0].path
    );
    assert!(!tmp.path().join("escapou.mp3").exists());
}
