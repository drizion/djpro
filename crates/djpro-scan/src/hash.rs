//! Hash rápido (spec §7.1, `quick_hash`): xxh3-128 sobre o tamanho e três amostras de 64 KiB
//! (início, meio, fim). Lê no máximo 192 KiB por arquivo, então é barato mesmo em WAV grandes.
//! Identifica arquivos movidos/renomeados; não substitui a assinatura completa (spec §7.4).

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use xxhash_rust::xxh3::Xxh3;

const SAMPLE: u64 = 64 * 1024;

pub fn quick_hash(path: &Path) -> io::Result<String> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut h = Xxh3::new();
    h.update(&len.to_le_bytes());
    let mut buf = vec![0_u8; usize::try_from(SAMPLE).unwrap_or(65_536)];
    let offsets: &[u64] = if len <= SAMPLE * 3 {
        &[0]
    } else {
        &[0, len / 2 - SAMPLE / 2, len - SAMPLE]
    };
    for &off in offsets {
        f.seek(SeekFrom::Start(off))?;
        let limit = if len <= SAMPLE * 3 { len } else { SAMPLE };
        let mut take = (&mut f).take(limit);
        loop {
            let n = take.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
    }
    Ok(format!("{:032x}", h.digest128()))
}
/// Hash de **todos** os bytes do arquivo (xxh3-128). Confirma duplicatas idênticas entre os
/// candidatos que o `quick_hash` aponta.
pub fn full_hash(path: &Path) -> io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = Xxh3::new();
    let mut buf = vec![0_u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:032x}", h.digest128()))
}

/// Hash de todos os bytes já na memória; o mesmo valor de [`full_hash`] para o mesmo conteúdo.
/// Permite ler o arquivo do disco uma vez só e usar os bytes para hash e decodificação.
#[must_use]
pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut h = Xxh3::new();
    h.update(bytes);
    format!("{:032x}", h.digest128())
}
