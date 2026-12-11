//! Arquivos de ajuste do aparelho (`DEVSETTING.DAT`, `MYSETTING*.DAT`, `DJMMYSETTING.DAT`,
//! `USBMNG.DAT`, pasta `CDJ/`): copiar de uma exportação real sem alterar (variante B) e mudar
//! **um** byte com o CRC16 recalculado (variante C). Issues #97 (A19) e #89 (A11).
//!
//! Só serve ao pendrive de diagnóstico: não é o fluxo do produto, não valida formato e não grava
//! em lugar nenhum além da pasta de saída.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Os quatro arquivos de ajuste, na ordem em que a variante C tenta alterá-los.
pub(crate) const SETTINGS_NAMES: [&str; 4] = [
    "DEVSETTING.DAT",
    "MYSETTING.DAT",
    "MYSETTING2.DAT",
    "DJMMYSETTING.DAT",
];

/// Tamanho do cabeçalho dos arquivos de ajuste (formato documentado pela comunidade).
const HEADER_LEN: usize = 104;

/// Um arquivo copiado da exportação real.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CopiedFile {
    /// Caminho relativo à raiz do pendrive, com `/`.
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
}

/// O que foi (ou não) encontrado na exportação real.
#[derive(Debug, Default)]
pub(crate) struct Collected {
    pub(crate) files: Vec<CopiedFile>,
    /// Nomes procurados que não existem na exportação.
    pub(crate) missing: Vec<String>,
}

/// CRC16 XMODEM (polinômio `0x1021`, inicial 0).
pub(crate) fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Onde o CRC está e o que ele cobre, descoberto conferindo o arquivo real.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CrcLayout {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) little_endian: bool,
}

impl CrcLayout {
    fn read(self, bytes: &[u8]) -> u16 {
        let raw = [bytes[self.end], bytes[self.end + 1]];
        if self.little_endian {
            u16::from_le_bytes(raw)
        } else {
            u16::from_be_bytes(raw)
        }
    }

    /// Recalcula o CRC e grava no lugar.
    pub(crate) fn refresh(self, bytes: &mut [u8]) -> u16 {
        let crc = crc16_xmodem(&bytes[self.start..self.end]);
        let raw = if self.little_endian {
            crc.to_le_bytes()
        } else {
            crc.to_be_bytes()
        };
        bytes[self.end..self.end + 2].copy_from_slice(&raw);
        crc
    }
}

/// Procura um intervalo e uma ordem de bytes para os quais o CRC gravado confere. `None` se
/// nenhum confere: aí o arquivo **não** é alterado (não dá para recalcular com segurança).
pub(crate) fn detect_crc(bytes: &[u8]) -> Option<CrcLayout> {
    if bytes.len() < HEADER_LEN + 8 {
        return None;
    }
    for start in [HEADER_LEN, 0] {
        for end in [bytes.len() - 4, bytes.len() - 2] {
            for little_endian in [false, true] {
                let layout = CrcLayout {
                    start,
                    end,
                    little_endian,
                };
                if crc16_xmodem(&bytes[start..end]) == layout.read(bytes) {
                    return Some(layout);
                }
            }
        }
    }
    None
}

/// O que a variante C mudou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Alteration {
    pub(crate) path: String,
    pub(crate) offset: usize,
    pub(crate) before: u8,
    pub(crate) after: u8,
    pub(crate) crc_before: u16,
    pub(crate) crc_after: u16,
}

/// Escolhe o byte a mudar: o primeiro do corpo que vale `0x80` ou `0x81` (cada opção do arquivo
/// começa assim) vira o outro valor.
fn pick_option_byte(bytes: &[u8], layout: CrcLayout) -> Option<(usize, u8)> {
    let from = layout.start.max(HEADER_LEN);
    (from..layout.end)
        .find(|&i| bytes[i] == 0x80 || bytes[i] == 0x81)
        .map(|i| (i, bytes[i] ^ 1))
}

/// Pedido explícito de alteração (`ARQUIVO@DESLOCAMENTO=VALOR`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AlterRequest {
    pub(crate) name: String,
    pub(crate) offset: usize,
    pub(crate) value: u8,
}

/// Lê `DEVSETTING.DAT@0x6c=0x81` (deslocamento e valor em decimal ou `0x`).
pub(crate) fn parse_alter(text: &str) -> Result<AlterRequest, String> {
    let bad = || format!("use ARQUIVO@DESLOCAMENTO=VALOR (recebi `{text}`)");
    let (name, rest) = text.split_once('@').ok_or_else(bad)?;
    let (offset, value) = rest.split_once('=').ok_or_else(bad)?;
    let number = |s: &str| -> Result<usize, String> {
        let s = s.trim();
        match s.strip_prefix("0x") {
            Some(hex) => usize::from_str_radix(hex, 16),
            None => s.parse(),
        }
        .map_err(|_| bad())
    };
    Ok(AlterRequest {
        name: name.trim().to_owned(),
        offset: number(offset)?,
        value: u8::try_from(number(value)?).map_err(|_| bad())?,
    })
}

/// Altera **um** byte de um dos arquivos de ajuste e recalcula o CRC. Devolve `None` (e não mexe
/// em nada) se nenhum arquivo de ajuste tem CRC que confira.
pub(crate) fn alter(
    files: &mut [CopiedFile],
    request: Option<&AlterRequest>,
) -> Option<Alteration> {
    let candidates: Vec<&str> = match request {
        Some(r) => vec![r.name.as_str()],
        None => SETTINGS_NAMES.to_vec(),
    };
    for name in candidates {
        let Some(file) = files.iter_mut().find(|f| {
            f.path
                .rsplit('/')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) else {
            continue;
        };
        let Some(layout) = detect_crc(&file.bytes) else {
            continue;
        };
        let (offset, after) = match request {
            Some(r) if r.offset >= layout.start && r.offset < layout.end => (r.offset, r.value),
            Some(_) => continue,
            None => match pick_option_byte(&file.bytes, layout) {
                Some(pick) => pick,
                None => continue,
            },
        };
        let before = file.bytes[offset];
        let crc_before = layout.read(&file.bytes);
        file.bytes[offset] = after;
        let crc_after = layout.refresh(&mut file.bytes);
        return Some(Alteration {
            path: file.path.clone(),
            offset,
            before,
            after,
            crc_before,
            crc_after,
        });
    }
    None
}

/// Acha `name` dentro de `dir` sem diferenciar maiúsculas de minúsculas.
fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        e.file_name()
            .to_str()
            .filter(|n| n.eq_ignore_ascii_case(name))
            .map(|_| e.path())
    })
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<CopiedFile>) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.flatten().collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = format!("{prefix}/{name}");
        if e.file_type()?.is_dir() {
            walk(&e.path(), &rel, out)?;
        } else {
            out.push(CopiedFile {
                path: rel,
                bytes: fs::read(e.path())?,
            });
        }
    }
    Ok(())
}

/// Lê, sem alterar, os arquivos de ajuste de uma exportação real. Cada um mantém o lugar onde
/// foi encontrado (raiz ou `PIONEER/`), porque ainda não se sabe qual o aparelho espera.
pub(crate) fn collect(real_export: &Path) -> io::Result<Collected> {
    let mut found = Collected::default();
    let pioneer = find_ci(real_export, "PIONEER");
    for name in SETTINGS_NAMES {
        let hit = find_ci(real_export, name)
            .map(|p| (name.to_owned(), p))
            .or_else(|| {
                let p = find_ci(pioneer.as_deref()?, name)?;
                Some((format!("PIONEER/{name}"), p))
            });
        match hit {
            Some((path, real)) => found.files.push(CopiedFile {
                path,
                bytes: fs::read(real)?,
            }),
            None => found.missing.push(name.to_owned()),
        }
    }
    let usbmng = pioneer
        .as_deref()
        .and_then(|p| find_ci(p, "USBANLZ"))
        .and_then(|d| find_ci(&d, "USBMNG.DAT"));
    match usbmng {
        Some(p) => found.files.push(CopiedFile {
            path: "PIONEER/USBANLZ/USBMNG.DAT".into(),
            bytes: fs::read(p)?,
        }),
        None => found.missing.push("PIONEER/USBANLZ/USBMNG.DAT".into()),
    }
    match find_ci(real_export, "CDJ").filter(|p| p.is_dir()) {
        Some(dir) => walk(&dir, "CDJ", &mut found.files)?,
        None => found.missing.push("CDJ/".into()),
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arquivo sintético: cabeçalho de 104 bytes, corpo de 32, CRC (BE) e 2 bytes zerados.
    fn sample() -> Vec<u8> {
        let mut v = vec![0_u8; HEADER_LEN];
        v[..4].copy_from_slice(&[0x78, 0x56, 0x34, 0x12]);
        let mut body = vec![0_u8; 32];
        body[3] = 0x80;
        body[4] = 0x81;
        v.extend_from_slice(&body);
        let crc = crc16_xmodem(&body);
        v.extend_from_slice(&crc.to_be_bytes());
        v.extend_from_slice(&[0, 0]);
        v
    }

    #[test]
    fn crc_xmodem_matches_the_standard_check_value() {
        assert_eq!(crc16_xmodem(b"123456789"), 0x31C3);
    }

    #[test]
    fn detects_the_crc_range_and_refuses_files_that_do_not_match() {
        let bytes = sample();
        let layout = detect_crc(&bytes).expect("confere");
        assert_eq!(layout.start, HEADER_LEN);
        assert_eq!(layout.end, bytes.len() - 4);
        let mut broken = bytes;
        broken[HEADER_LEN + 10] ^= 0xff;
        assert_eq!(detect_crc(&broken), None);
    }

    #[test]
    fn alter_flips_one_option_byte_and_keeps_the_crc_valid() {
        let original = sample();
        let mut files = vec![CopiedFile {
            path: "DEVSETTING.DAT".into(),
            bytes: original.clone(),
        }];
        let done = alter(&mut files, None).expect("alterou");
        assert_eq!(
            (done.offset, done.before, done.after),
            (HEADER_LEN + 3, 0x80, 0x81)
        );
        assert_ne!(done.crc_before, done.crc_after);
        let changed = &files[0].bytes;
        assert!(detect_crc(changed).is_some(), "CRC novo confere");
        let diff: Vec<_> = (0..original.len())
            .filter(|&i| original[i] != changed[i])
            .collect();
        assert_eq!(diff.len(), 3, "um byte de dados e os dois do CRC: {diff:?}");
    }

    #[test]
    fn alter_refuses_when_no_file_has_a_matching_crc() {
        let mut bytes = sample();
        bytes[HEADER_LEN + 8] ^= 1;
        let mut files = vec![CopiedFile {
            path: "MYSETTING.DAT".into(),
            bytes: bytes.clone(),
        }];
        assert_eq!(alter(&mut files, None), None);
        assert_eq!(files[0].bytes, bytes);
    }

    #[test]
    fn explicit_request_outside_the_body_is_refused() {
        let mut files = vec![CopiedFile {
            path: "PIONEER/DEVSETTING.DAT".into(),
            bytes: sample(),
        }];
        let outside = parse_alter("DEVSETTING.DAT@0x2=0x81").unwrap();
        assert_eq!(alter(&mut files, Some(&outside)), None);
        let inside = parse_alter("devsetting.dat@108=0x81").unwrap();
        let done = alter(&mut files, Some(&inside)).expect("alterou");
        assert_eq!((done.offset, done.after), (108, 0x81));
    }

    #[test]
    fn parse_alter_rejects_garbage() {
        assert!(parse_alter("sem-formato").is_err());
        assert!(parse_alter("A@1=300").is_err());
    }
}
