//! Banco local da área de trabalho (`Nome.djpro.d/library.db`).
//!
//! - SQLite em modo WAL, chaves estrangeiras ligadas.
//! - Migrações versionadas em `migrations/NNN_nome.sql`, aplicadas ao abrir.
//!   **Nunca edite uma migração já publicada**: crie uma nova.
//! - Todo o banco é reconstruível por rescan + reanálise, exceto histórico e edições
//!   ainda não gravadas nos arquivos (spec §17.2).
//!
//! Repositórios (faixas, gêneros, histórico...) entram como módulos deste crate,
//! recebendo `&Connection`/`&Transaction` — nada de SQL espalhado em outros crates.

pub mod artwork;
pub mod consolidate;
pub mod conversion;
pub mod cues;
pub mod duplicates;
pub mod edit;
pub mod export;
pub mod export_profiles;
pub mod genre_state;
pub mod genres;
pub mod history;
pub mod imported_files;
pub mod library;
pub mod manifest;
pub mod manual_playlists;
pub mod playlists;
pub mod portable_playlists;
pub mod query;
pub mod relocate;
pub mod signature;
pub mod suggestions;
pub mod timbre;
pub mod writeback;

use std::path::Path;

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

/// Nome do arquivo de banco dentro da pasta de cache.
pub const DB_FILE: &str = "library.db";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("falha ao migrar o banco: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("falha de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("valor inválido para {field}: {value:?}")]
    Invalid { field: &'static str, value: String },
}

impl Error {
    /// Código estável para a UI (`erro-<código>` no i18n).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid { .. } => "invalid-value",
            _ => "io",
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Lista de migrações, em ordem. Adicionar sempre no final.
fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("../migrations/001_inicial.sql")),
        M::up(include_str!("../migrations/002_duplicatas.sql")),
        M::up(include_str!("../migrations/003_assinatura.sql")),
        M::up(include_str!("../migrations/004_revisar.sql")),
        M::up(include_str!("../migrations/005_fonte_excluida.sql")),
        M::up(include_str!("../migrations/006_capa.sql")),
        M::up(include_str!("../migrations/007_perfis_exportacao.sql")),
        M::up(include_str!("../migrations/008_genero_estado.sql")),
        M::up(include_str!("../migrations/009_playlists_pastas.sql")),
        M::up(include_str!("../migrations/010_ausentes_dispensados.sql")),
    ])
}

/// Abre (criando se preciso) o banco de uma área de trabalho e aplica as migrações.
pub fn open(cache_dir: &Path) -> Result<Connection> {
    std::fs::create_dir_all(cache_dir)?;
    let mut conn = Connection::open(cache_dir.join(DB_FILE))?;
    configure(&conn)?;
    migrations().to_latest(&mut conn)?;
    tracing::debug!(dir = %cache_dir.display(), "banco aberto");
    Ok(conn)
}

/// Banco em memória, para testes.
pub fn open_in_memory() -> Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrations().to_latest(&mut conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        migrations().validate().unwrap();
    }

    #[test]
    fn opens_on_disk_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        drop(open(dir.path()).unwrap());
        let conn = open(dir.path()).unwrap();
        let tables: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'track'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 1);
    }
}
