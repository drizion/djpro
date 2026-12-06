//! Despeja o esquema e amostras de um `exportLibrary.db` (decifrado em memória).
#![allow(clippy::print_stdout, clippy::unwrap_used)]
use std::io::Cursor;

use djpro_pendrive::onelibrary::{key, sqlcipher};
use rusqlite::{Connection, types::ValueRef};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(path).unwrap();
    let (mut plain, _) =
        sqlcipher::decrypt_image(&bytes, key::passphrase().unwrap().as_bytes()).unwrap();
    // O banco está em modo WAL; sem o arquivo -shm só abre se tratado como rollback.
    plain[18] = 1;
    plain[19] = 1;
    let mut conn = Connection::open_in_memory().unwrap();
    conn.deserialize_read_exact(rusqlite::MAIN_DB, Cursor::new(&plain), plain.len(), true)
        .unwrap();
    let sql: Vec<String> = conn
        .prepare("SELECT name, sql FROM sqlite_master ORDER BY name")
        .unwrap()
        .query_map([], |r| {
            Ok(format!(
                "{}: {}",
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default()
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for s in &sql {
        println!("{s}");
    }
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for t in tables {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM \"{t}\""), [], |r| r.get(0))
            .unwrap();
        println!("== {t}: {n} linhas");
        let mut st = conn
            .prepare(&format!("SELECT * FROM \"{t}\" LIMIT 3"))
            .unwrap();
        let cols = st.column_count();
        let mut rows = st.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            let vals: Vec<String> = (0..cols)
                .map(|i| match r.get_ref(i).unwrap() {
                    ValueRef::Null => "NULL".into(),
                    ValueRef::Integer(v) => v.to_string(),
                    ValueRef::Real(v) => v.to_string(),
                    ValueRef::Text(v) => format!("{:?}", String::from_utf8_lossy(v)),
                    ValueRef::Blob(v) => format!("blob{}", v.len()),
                })
                .collect();
            println!("  {}", vals.join(" | "));
        }
    }
}
