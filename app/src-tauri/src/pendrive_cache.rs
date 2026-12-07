//! Cache da análise de cada faixa para a prévia do Pendrive DJPro.
//!
//! Decodificar o áudio (ondas, duração, BPM quando falta no catálogo) é a parte cara da prévia.
//! O resultado só depende do arquivo, então fica guardado na pasta de cache da área de trabalho,
//! numa chave com id, tamanho e data de modificação do arquivo: se o arquivo mudar, o cache
//! antigo simplesmente não é usado. É só otimização: qualquer problema vira "não achei" e a
//! faixa é analisada de novo.

use std::path::{Path, PathBuf};

use djpro_pendrive::waveform::Waveforms;

const MAGIC: &[u8; 5] = b"DJPA1";

/// O que se guarda de uma faixa já analisada.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cached {
    pub waveforms: Waveforms,
    pub duration_ms: u32,
    pub sample_rate: u32,
    /// BPM e primeira batida detectados, só se o catálogo não tinha BPM na análise.
    pub bpm: Option<(f64, f64)>,
    pub mp3_samples: Option<u32>,
}

/// Arquivo de cache de uma faixa, ou `None` se o arquivo da faixa não pôde ser examinado.
pub(crate) fn path_for(dir: &Path, id: i64, audio: &Path) -> Option<(PathBuf, u64)> {
    let meta = std::fs::metadata(audio).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((
        dir.join(format!("{id}-{}-{mtime}.djpa", meta.len())),
        meta.len(),
    ))
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(bytes);
}

pub(crate) fn encode(c: &Cached) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&c.duration_ms.to_le_bytes());
    out.extend_from_slice(&c.sample_rate.to_le_bytes());
    match c.bpm {
        Some((b, f)) => {
            out.push(1);
            out.extend_from_slice(&b.to_le_bytes());
            out.extend_from_slice(&f.to_le_bytes());
        }
        None => out.push(0),
    }
    match c.mp3_samples {
        Some(n) => {
            out.push(1);
            out.extend_from_slice(&n.to_le_bytes());
        }
        None => out.push(0),
    }
    let w = &c.waveforms;
    for part in [
        &w.pwav, &w.pwv2, &w.pwv3, &w.pwv4, &w.pwv5, &w.pwv6, &w.pwv7,
    ] {
        put_bytes(&mut out, part);
    }
    for g in w.pwvc {
        out.extend_from_slice(&g.to_le_bytes());
    }
    out
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn bytes(&mut self) -> Option<Vec<u8>> {
        let n = usize::try_from(self.u32()?).ok()?;
        self.take(n).map(<[u8]>::to_vec)
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Option<Cached> {
    let mut r = Reader(bytes);
    if r.take(MAGIC.len())? != MAGIC {
        return None;
    }
    let duration_ms = r.u32()?;
    let sample_rate = r.u32()?;
    let bpm = match r.u8()? {
        0 => None,
        1 => Some((r.f64()?, r.f64()?)),
        _ => return None,
    };
    let mp3_samples = match r.u8()? {
        0 => None,
        1 => Some(r.u32()?),
        _ => return None,
    };
    let waveforms = Waveforms {
        pwav: r.bytes()?,
        pwv2: r.bytes()?,
        pwv3: r.bytes()?,
        pwv4: r.bytes()?,
        pwv5: r.bytes()?,
        pwv6: r.bytes()?,
        pwv7: r.bytes()?,
        pwvc: [r.u16()?, r.u16()?, r.u16()?],
    };
    if !r.0.is_empty() {
        return None;
    }
    Some(Cached {
        waveforms,
        duration_ms,
        sample_rate,
        bpm,
        mp3_samples,
    })
}

pub(crate) fn load(file: &Path) -> Option<Cached> {
    decode(&std::fs::read(file).ok()?)
}

pub(crate) fn store(file: &Path, c: &Cached) {
    if let Some(dir) = file.parent()
        && std::fs::create_dir_all(dir).is_ok()
        && let Err(e) = std::fs::write(file, encode(c))
    {
        tracing::warn!(error = %e, "não foi possível gravar o cache da análise");
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn sample() -> Cached {
        Cached {
            waveforms: Waveforms {
                pwav: vec![1, 2, 3],
                pwv2: vec![4],
                pwv3: vec![5, 6],
                pwv4: vec![7; 12],
                pwv5: vec![8; 4],
                pwv6: vec![9; 6],
                pwv7: vec![10; 9],
                pwvc: [100, 200, 300],
            },
            duration_ms: 215_000,
            sample_rate: 44_100,
            bpm: Some((124.5, 312.0)),
            mp3_samples: Some(9_480_000),
        }
    }

    #[test]
    fn round_trip() {
        let c = sample();
        assert_eq!(decode(&encode(&c)), Some(c.clone()));
        let none = Cached {
            bpm: None,
            mp3_samples: None,
            ..c
        };
        assert_eq!(decode(&encode(&none)), Some(none));
    }

    #[test]
    fn corrupt_or_foreign_data_is_a_miss() {
        let good = encode(&sample());
        assert_eq!(decode(&good[..good.len() - 1]), None);
        let mut extra = good.clone();
        extra.push(0);
        assert_eq!(decode(&extra), None);
        let mut bad = good;
        bad[0] = b'X';
        assert_eq!(decode(&bad), None);
        assert_eq!(decode(b""), None);
    }

    #[test]
    fn key_changes_with_the_file() {
        let dir = tempfile::tempdir().expect("pasta");
        let audio = dir.path().join("a.mp3");
        std::fs::write(&audio, b"abc").expect("grava");
        let (first, _) = path_for(dir.path(), 7, &audio).expect("chave");
        std::fs::write(&audio, b"abcd").expect("regrava");
        let (second, _) = path_for(dir.path(), 7, &audio).expect("chave");
        assert_ne!(first, second);
    }
}
