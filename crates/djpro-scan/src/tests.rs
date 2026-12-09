#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use std::{fs, path::Path, sync::Mutex};

use djpro_core::jobs::NoProgress;

use super::*;

/// WAV PCM 16-bit mono 44,1 kHz com `secs` segundos de um tom simples.
fn write_wav(path: &Path, secs: u32, freq: f32) {
    let rate = 44_100_u32;
    let n = rate * secs;
    let data_len = n * 2;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16_u32.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1_u16.to_le_bytes()); // mono
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2_u16.to_le_bytes());
    b.extend_from_slice(&16_u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        let s = (i as f32 / rate as f32 * freq * std::f32::consts::TAU).sin() * 8000.0;
        b.extend_from_slice(&(s as i16).to_le_bytes());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(path, b).unwrap();
}

#[derive(Default)]
struct Collect(Mutex<Vec<JobProgress>>);
impl ProgressSink for Collect {
    fn report(&self, p: JobProgress) {
        self.0.lock().unwrap().push(p);
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    music: PathBuf,
    ws: Workspace,
    conn: Connection,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("Musicas");
    write_wav(&music.join("Fisher - Losing It.wav"), 1, 440.0);
    write_wav(&music.join("House/Mochakk - Jealous.wav"), 1, 550.0);
    write_wav(&music.join("House/Sub/Deep.wav"), 2, 330.0);
    write_wav(&music.join("_lixo/descartada.wav"), 1, 220.0);
    write_wav(&music.join(".oculta/x.wav"), 1, 220.0);
    fs::write(music.join("capa.jpg"), b"nao e audio").unwrap();
    fs::write(music.join("quebrada.mp3"), b"isto nao e um mp3").unwrap();

    let mut ws = Workspace::create(dir.path().join("t.djpro"), "t").unwrap();
    ws.add_source(&music);
    ws.config.sources[0].exclude_globs = vec!["_lixo/**".into()];
    let conn = djpro_db::open_in_memory().unwrap();
    Fixture {
        _dir: dir,
        music,
        ws,
        conn,
    }
}

#[test]
fn first_scan_finds_audio_respecting_exclusions() {
    let mut f = fixture();
    let sink = Collect::default();
    let r = scan_workspace(&f.ws, &mut f.conn, &sink, &CancelToken::default()).unwrap();

    assert_eq!(
        r.found, 4,
        "3 wav + 1 mp3 quebrado; exclui _lixo, oculta e jpg"
    );
    assert_eq!(r.new_or_changed, 4);
    assert_eq!(r.unreadable, 1);
    assert!(!r.canceled);

    let s = djpro_db::library::stats(&f.conn).unwrap();
    assert_eq!(s.total, 4);
    assert_eq!(s.corrupt, 1);
    let dur: i64 = f
        .conn
        .query_row(
            "SELECT duration_ms FROM track WHERE rel_path = 'House/Sub/Deep.wav'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        (1900..=2100).contains(&dur),
        "duração lida das propriedades: {dur}"
    );

    let last = sink.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last.stage_key, stage::DONE);
}

#[test]
fn rescan_is_incremental_and_tracks_missing_files() {
    let mut f = fixture();
    let none = NoProgress;
    let cancel = CancelToken::default();
    scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();

    let r = scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    assert_eq!((r.unchanged, r.new_or_changed, r.missing), (4, 0, 0));

    // Arquivo alterado (tamanho diferente) e arquivo removido.
    write_wav(&f.music.join("Fisher - Losing It.wav"), 2, 440.0);
    fs::remove_file(f.music.join("House/Mochakk - Jealous.wav")).unwrap();
    let r = scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    assert_eq!((r.found, r.new_or_changed, r.missing), (3, 1, 1));

    let s = djpro_db::library::stats(&f.conn).unwrap();
    assert_eq!((s.total, s.missing_files), (3, 1));
}

#[test]
fn unreachable_source_is_reported_not_fatal() {
    let mut f = fixture();
    f.ws.add_source(f.music.join("nao-existe"));
    let r = scan_workspace(&f.ws, &mut f.conn, &NoProgress, &CancelToken::default()).unwrap();
    assert_eq!(r.unreachable_sources.len(), 1);
    assert_eq!(r.found, 4);
}

#[test]
fn canceled_before_start_writes_nothing() {
    let mut f = fixture();
    let cancel = CancelToken::default();
    cancel.cancel();
    let r = scan_workspace(&f.ws, &mut f.conn, &NoProgress, &cancel).unwrap();
    assert!(r.canceled);
    assert_eq!(djpro_db::library::stats(&f.conn).unwrap().total, 0);
}

#[test]
fn quick_hash_identifies_content() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, c) = (
        dir.path().join("a.wav"),
        dir.path().join("b.wav"),
        dir.path().join("c.wav"),
    );
    write_wav(&a, 3, 440.0);
    fs::copy(&a, &b).unwrap();
    write_wav(&c, 3, 441.0);
    assert_eq!(quick_hash(&a).unwrap(), quick_hash(&b).unwrap());
    assert_ne!(quick_hash(&a).unwrap(), quick_hash(&c).unwrap());
}

fn track_at(conn: &Connection, rel: &str) -> (i64, String) {
    conn.query_row(
        "SELECT id, status FROM track WHERE rel_path = ?1",
        [rel],
        |r| Ok((r.get(0).unwrap(), r.get(1).unwrap())),
    )
    .unwrap()
}

#[test]
fn moved_file_is_relinked_automatically_keeping_the_track() {
    let mut f = fixture();
    let none = NoProgress;
    let cancel = CancelToken::default();
    scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    let (id, _) = track_at(&f.conn, "House/Mochakk - Jealous.wav");
    // Dado do usuário na faixa antiga.
    f.conn
        .execute("UPDATE track SET rating = 4, dirty = 1 WHERE id = ?1", [id])
        .unwrap();

    fs::create_dir_all(f.music.join("Novo")).unwrap();
    fs::rename(
        f.music.join("House/Mochakk - Jealous.wav"),
        f.music.join("Novo/Mochakk - Jealous.wav"),
    )
    .unwrap();
    let r = scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    assert_eq!((r.missing, r.relocated), (1, 1));

    // A mesma faixa (mesmo id, com a nota) passa a apontar para o endereço novo.
    let (same, status) = track_at(&f.conn, "Novo/Mochakk - Jealous.wav");
    assert_eq!((same, status.as_str()), (id, "ok"));
    let s = djpro_db::library::stats(&f.conn).unwrap();
    assert_eq!((s.total, s.missing_files), (4, 0));
    let rating: i64 = f
        .conn
        .query_row("SELECT rating FROM track WHERE id = ?1", [id], |r| r.get(0))
        .unwrap();
    assert_eq!(rating, 4);
}

#[test]
fn deleted_file_stays_missing_and_old_twin_is_not_taken_for_a_move() {
    let mut f = fixture();
    let none = NoProgress;
    let cancel = CancelToken::default();
    // Uma cópia idêntica já existia antes (ex.: grupo de duplicatas).
    fs::copy(
        f.music.join("Fisher - Losing It.wav"),
        f.music.join("House/Fisher - Losing It (copia).wav"),
    )
    .unwrap();
    scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    fs::remove_file(f.music.join("House/Fisher - Losing It (copia).wav")).unwrap();
    let r = scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    assert_eq!((r.missing, r.relocated), (1, 0));
    let s = djpro_db::library::stats(&f.conn).unwrap();
    assert_eq!(s.missing_files, 1);
}

#[test]
fn ambiguous_copies_are_left_for_the_user() {
    let mut f = fixture();
    let none = NoProgress;
    let cancel = CancelToken::default();
    scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    // Um arquivo some e aparecem duas cópias idênticas: não dá para saber qual é "o movido".
    let src = f.music.join("Fisher - Losing It.wav");
    fs::create_dir_all(f.music.join("A")).unwrap();
    fs::create_dir_all(f.music.join("B")).unwrap();
    fs::copy(&src, f.music.join("A/x.wav")).unwrap();
    fs::copy(&src, f.music.join("B/x.wav")).unwrap();
    fs::remove_file(&src).unwrap();
    let r = scan_workspace(&f.ws, &mut f.conn, &none, &cancel).unwrap();
    assert_eq!((r.missing, r.relocated), (1, 0));
}
