//! Arquivos de ajuste do aparelho (`DEVSETTING.DAT`, `MYSETTING*.DAT`, `DJMMYSETTING.DAT`,
//! `USBMNG.DAT`, pasta `CDJ/`): copiar de uma exportação real sem alterar (variante B) e mudar
//! **um** byte com o CRC16 recalculado (variante C). Issues #97 (A19) e #89 (A11).
//!
//! Só serve ao pendrive de diagnóstico: não é o fluxo do produto, não valida formato e não grava
//! em lugar nenhum além da pasta de saída.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use djpro_pendrive::settings::{DeviceSettings, SettingsFile, SettingsKind, crc16_xmodem};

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
    /// Resultado da conferência da #89 (`settings::SettingsFile::validate`) de cada arquivo de
    /// ajuste copiado: `Ok` ou o motivo da recusa. A cópia vai igual mesmo se for recusada (o
    /// objetivo da variante B é levar o arquivo real ao aparelho); só a variante C exige `Ok`.
    pub(crate) checks: Vec<(String, Result<(), String>)>,
}

/// Onde o CRC fica e o que ele cobre num arquivo de ajuste (formato da #89): o CRC é um `u16`
/// little-endian no rodapé; cobre o corpo (a partir do byte 104) ou, no `DJMMYSETTING.DAT`, tudo
/// antes do rodapé.
fn crc_range(kind: SettingsKind, len: usize) -> (usize, usize) {
    let start = if kind == SettingsKind::DjmMySetting {
        0
    } else {
        HEADER_LEN
    };
    (start, len - 4)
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

/// Altera **um** byte do corpo de um arquivo de ajuste **que passa na conferência da #89**
/// (`settings::SettingsFile::validate`) e recalcula o CRC. Sem pedido, escolhe o primeiro byte do
/// corpo que vale `0x80` ou `0x81` (cada opção começa assim) e troca pelo outro. Devolve `None`,
/// sem mexer em nada, se nenhum arquivo serve. O resultado é conferido de novo antes de sair.
pub(crate) fn alter(
    files: &mut [CopiedFile],
    request: Option<&AlterRequest>,
) -> Option<Alteration> {
    let names: Vec<&str> = match request {
        Some(r) => vec![r.name.as_str()],
        None => SettingsKind::ALL
            .iter()
            .map(|k| k.file_name())
            .collect::<Vec<_>>(),
    };
    // A ordem de tentativa é a do `DEVSETTING.DAT` primeiro (muda o visual do aparelho).
    let mut names = names;
    names.sort_by_key(|n| *n != "DEVSETTING.DAT");
    for name in names {
        let Some(kind) = SettingsKind::from_file_name(name) else {
            continue;
        };
        let Some(file) = files.iter_mut().find(|f| {
            f.path
                .rsplit('/')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) else {
            continue;
        };
        if SettingsFile::validate(kind, file.bytes.clone()).is_err() {
            continue;
        }
        let (start, end) = crc_range(kind, file.bytes.len());
        let body = HEADER_LEN..end;
        let (offset, after) = match request {
            Some(r) if body.contains(&r.offset) => (r.offset, r.value),
            Some(_) => continue,
            None => match body.clone().find(|&i| matches!(file.bytes[i], 0x80 | 0x81)) {
                Some(i) => (i, file.bytes[i] ^ 1),
                None => continue,
            },
        };
        let before = file.bytes[offset];
        let crc_before = u16::from_le_bytes([file.bytes[end], file.bytes[end + 1]]);
        let mut changed = file.bytes.clone();
        changed[offset] = after;
        let crc_after = crc16_xmodem(&changed[start..end]);
        changed[end..end + 2].copy_from_slice(&crc_after.to_le_bytes());
        if SettingsFile::validate(kind, changed.clone()).is_err() {
            continue;
        }
        file.bytes = changed;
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

/// Separa o que o compositor da #89 leva (ajustes que passam na conferência, sempre para
/// `PIONEER/`) do que é copiado igual onde estava.
pub(crate) fn split_settings(files: &[CopiedFile]) -> (Option<DeviceSettings>, Vec<CopiedFile>) {
    let mut ok = Vec::new();
    let mut rest = Vec::new();
    for f in files {
        let name = f.path.rsplit('/').next().unwrap_or_default();
        let valid = SettingsKind::from_file_name(name)
            .is_some_and(|k| SettingsFile::validate(k, f.bytes.clone()).is_ok());
        if valid {
            ok.push((name.to_owned(), f.bytes.clone()));
        } else {
            rest.push(f.clone());
        }
    }
    (DeviceSettings::from_files(ok).ok(), rest)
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
            Some((path, real)) => {
                let bytes = fs::read(real)?;
                let check = SettingsKind::from_file_name(name)
                    .ok_or_else(|| "nome desconhecido".to_owned())
                    .and_then(|k| {
                        SettingsFile::validate(k, bytes.clone())
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    });
                found.checks.push((path.clone(), check));
                found.files.push(CopiedFile { path, bytes });
            }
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

    /// Arquivo válido pela #89: cabeçalho de 104 bytes, corpo, CRC little-endian e 2 bytes de sobra.
    fn sample(kind: SettingsKind) -> Vec<u8> {
        let mut v = vec![0_u8; HEADER_LEN];
        v[..4].copy_from_slice(&96_u32.to_le_bytes());
        v[100..104].copy_from_slice(&u32::try_from(kind.body_len()).unwrap().to_le_bytes());
        let mut body = vec![0_u8; kind.body_len()];
        body[3] = 0x80;
        body[4] = 0x81;
        v.extend_from_slice(&body);
        let (start, _) = crc_range(kind, v.len() + 4);
        let crc = crc16_xmodem(&v[start..]);
        v.extend_from_slice(&crc.to_le_bytes());
        v.extend_from_slice(&[0, 0]);
        v
    }

    fn file(name: &str, kind: SettingsKind) -> CopiedFile {
        CopiedFile {
            path: name.into(),
            bytes: sample(kind),
        }
    }

    #[test]
    fn samples_pass_the_89_validation() {
        for k in SettingsKind::ALL {
            assert!(SettingsFile::validate(k, sample(k)).is_ok(), "{k:?}");
        }
    }

    #[test]
    fn alter_flips_one_option_byte_and_keeps_the_crc_valid() {
        for kind in SettingsKind::ALL {
            let original = sample(kind);
            let mut files = vec![file(kind.file_name(), kind)];
            let done = alter(&mut files, None).expect("alterou");
            assert_eq!(
                (done.offset, done.before, done.after),
                (HEADER_LEN + 3, 0x80, 0x81)
            );
            assert_ne!(done.crc_before, done.crc_after);
            let changed = &files[0].bytes;
            assert!(SettingsFile::validate(kind, changed.clone()).is_ok());
            let diff = (0..original.len())
                .filter(|&i| original[i] != changed[i])
                .count();
            assert_eq!(diff, 3, "{kind:?}: um byte de dados e os dois do CRC");
        }
    }

    #[test]
    fn alter_prefers_devsetting_and_skips_files_that_do_not_validate() {
        let mut broken = file("MYSETTING.DAT", SettingsKind::MySetting);
        broken.bytes[HEADER_LEN + 8] ^= 1;
        let mut files = vec![broken.clone()];
        assert_eq!(alter(&mut files, None), None);
        assert_eq!(files[0], broken);
        files.push(file("PIONEER/DEVSETTING.DAT", SettingsKind::DevSetting));
        let done = alter(&mut files, None).expect("alterou");
        assert_eq!(done.path, "PIONEER/DEVSETTING.DAT");
    }

    #[test]
    fn explicit_request_outside_the_body_is_refused() {
        let mut files = vec![file("PIONEER/DEVSETTING.DAT", SettingsKind::DevSetting)];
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
