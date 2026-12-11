//! Gravação **durável** no pendrive (spec §14.2.8, "Gravar com segurança").
//!
//! Em FAT32/exFAT o sistema guarda as gravações em cache: um arquivo "gravado" pode ainda não ter
//! chegado ao pendrive, e a ordem em que chega não é a ordem em que foi pedida. Se o DJ retirar o
//! pendrive logo depois, banco e arquivos podem ficar fora de sincronia. Por isso cada arquivo é
//! descarregado (`fsync`) **antes** de ser renomeado para o lugar definitivo, e as pastas são
//! descarregadas depois, para que os nomes também estejam no disco. Qualquer falha de descarga
//! é erro (a aplicação desfaz tudo pelo backup).

use std::io::Write as _;
use std::path::Path;

#[cfg(test)]
thread_local! {
    /// Testes: faz a N-ésima descarga (contando de 1) falhar.
    static FAIL_AT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Só para testes: a `n`-ésima chamada de descarga desta thread falha (`None` desliga).
#[cfg(test)]
pub(crate) fn fail_flush_at(n: Option<usize>) {
    FAIL_AT.with(|c| c.set(n));
}

#[cfg(test)]
fn injected_failure() -> std::io::Result<()> {
    FAIL_AT.with(|c| match c.get() {
        Some(1) => {
            c.set(None);
            Err(std::io::Error::other("falha simulada na descarga"))
        }
        Some(n) => {
            c.set(Some(n - 1));
            Ok(())
        }
        None => Ok(()),
    })
}

#[cfg(not(test))]
#[allow(clippy::unnecessary_wraps)]
fn injected_failure() -> std::io::Result<()> {
    Ok(())
}

/// Descarrega um arquivo já escrito para o dispositivo.
///
/// # Errors
///
/// Se o arquivo não abrir ou o sistema recusar a descarga.
pub fn sync_file(path: &Path) -> std::io::Result<()> {
    injected_failure()?;
    // Escrita é exigida por `FlushFileBuffers` no Windows; nada é escrito.
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .sync_all()
}

/// Descarrega uma pasta (os nomes dentro dela). No Windows o sistema não oferece isso para pastas;
/// lá, a descarga dos arquivos e a ejeção cobrem o caso.
///
/// # Errors
///
/// Em sistemas Unix, se a pasta não abrir ou o sistema recusar a descarga.
pub fn sync_dir(path: &Path) -> std::io::Result<()> {
    injected_failure()?;
    #[cfg(unix)]
    {
        std::fs::File::open(path)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

/// Grava `bytes` em `path` e descarrega.
///
/// # Errors
///
/// Erros de E/S ou de descarga.
pub fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    injected_failure()?;
    file.sync_all()
}

/// Copia `from` para `to` (em fluxo, sem carregar o arquivo inteiro) e descarrega o destino.
///
/// # Errors
///
/// Erros de E/S ou de descarga.
pub fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut file = std::fs::File::create(to)?;
    std::io::copy(&mut source, &mut file)?;
    injected_failure()?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_copies_are_complete_and_a_simulated_failure_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        write_file(&a, b"abc").unwrap();
        let b = dir.path().join("b");
        copy_file(&a, &b).unwrap();
        assert_eq!(std::fs::read(&b).unwrap(), b"abc");
        sync_dir(dir.path()).unwrap();
        sync_file(&a).unwrap();

        fail_flush_at(Some(2));
        sync_file(&a).unwrap();
        assert!(sync_dir(dir.path()).is_err());
        sync_dir(dir.path()).unwrap();
    }
}
