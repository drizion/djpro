//! Tabela de partição do pendrive: MBR × GPT (spec §14.2.8).
//!
//! Aparelhos Pioneer antigos podem não ler pendrive com **GPT**, mesmo em FAT32 (pista de
//! terceiros, a confirmar no teste em hardware). Este módulo só **detecta**: pergunta ao sistema
//! operacional qual é a tabela do disco que contém o volume. O DJPro **nunca formata nem
//! reparticiona**: com GPT ele só avisa, e o DJ decide se refaz o pendrive por conta própria.
//!
//! A detecção usa as ferramentas do próprio sistema (PowerShell, `diskutil`, `lsblk`), como a
//! ejeção ([`crate::eject`]). Se a ferramenta não existe ou a saída não é entendida, o resultado
//! é [`PartitionScheme::Unknown`]: na dúvida o DJPro não afirma nada.

use std::path::Path;
use std::process::Command;

/// Tabela de partição do disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartitionScheme {
    /// MBR (também chamada de "dos" ou "FDisk"): a que os aparelhos antigos conhecem.
    Mbr,
    /// GPT: pode não ser lida por aparelhos antigos.
    Gpt,
    /// Não foi possível descobrir (ferramenta ausente, sem permissão, saída desconhecida) ou o
    /// disco não tem tabela (ex.: volume sem partição).
    Unknown,
}

impl PartitionScheme {
    /// Código estável para a UI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Mbr => "mbr",
            Self::Gpt => "gpt",
            Self::Unknown => "unknown",
        }
    }

    /// `true` quando o DJPro deve avisar que aparelhos antigos podem não ler o pendrive.
    #[must_use]
    pub fn needs_warning(self) -> bool {
        self == Self::Gpt
    }
}

/// Windows: saída de `Get-Partition … | Get-Disk` (`PartitionStyle`: `MBR`, `GPT` ou `RAW`).
#[must_use]
pub fn parse_windows(output: &str) -> PartitionScheme {
    match output.trim().to_ascii_uppercase().as_str() {
        "MBR" => PartitionScheme::Mbr,
        "GPT" => PartitionScheme::Gpt,
        _ => PartitionScheme::Unknown,
    }
}

/// Linux: saída de `lsblk -no PTTYPE -s <dispositivo>`; a primeira linha preenchida vale (a
/// partição não tem tipo; o disco que a contém tem `dos` ou `gpt`).
#[must_use]
pub fn parse_lsblk(output: &str) -> PartitionScheme {
    let first = output.lines().map(str::trim).find(|l| !l.is_empty());
    match first.map(str::to_ascii_lowercase).as_deref() {
        Some("dos" | "mbr") => PartitionScheme::Mbr,
        Some("gpt") => PartitionScheme::Gpt,
        _ => PartitionScheme::Unknown,
    }
}

/// macOS: o disco que contém o volume, na saída de `diskutil info <ponto>` (`Part of Whole:`).
#[must_use]
pub fn parse_macos_whole_disk(info: &str) -> Option<String> {
    info.lines().find_map(|l| {
        let (key, value) = l.split_once(':')?;
        let value = value.trim();
        (key.trim() == "Part of Whole" && !value.is_empty()).then(|| value.to_owned())
    })
}

/// macOS: saída de `diskutil list <disco>`; a linha `0:` traz o esquema.
#[must_use]
pub fn parse_macos_list(output: &str) -> PartitionScheme {
    for line in output.lines() {
        let line = line.trim_start();
        if line.starts_with("0:") {
            if line.contains("FDisk_partition_scheme") {
                return PartitionScheme::Mbr;
            }
            if line.contains("GUID_partition_scheme") {
                return PartitionScheme::Gpt;
            }
            return PartitionScheme::Unknown;
        }
    }
    PartitionScheme::Unknown
}

/// Letra da unidade (`G`) de um caminho como `G:\`.
fn drive_letter(mount: &str) -> Option<char> {
    let mut chars = mount.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    (chars.next() == Some(':')).then(|| letter.to_ascii_uppercase())
}

/// Comando do Windows: tabela do disco da unidade (só leitura).
fn windows_script(mount: &str) -> Option<String> {
    let letter = drive_letter(mount)?;
    Some(format!(
        "(Get-Partition -DriveLetter {letter} | Get-Disk).PartitionStyle"
    ))
}

/// Executa e devolve a saída padrão, ou `None` se falhar ou o programa não existir.
fn capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Descobre a tabela de partição do disco que contém o volume montado em `mount`. Só leitura:
/// nada é gravado no pendrive. Qualquer falha vira [`PartitionScheme::Unknown`].
#[must_use]
pub fn detect(mount: &Path) -> PartitionScheme {
    let text = mount.to_string_lossy().into_owned();
    if cfg!(windows) {
        let Some(script) = windows_script(&text) else {
            return PartitionScheme::Unknown;
        };
        capture(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-Command", &script],
        )
        .map_or(PartitionScheme::Unknown, |o| parse_windows(&o))
    } else if cfg!(target_os = "macos") {
        let Some(info) = capture("diskutil", &["info", &text]) else {
            return PartitionScheme::Unknown;
        };
        let Some(whole) = parse_macos_whole_disk(&info) else {
            return PartitionScheme::Unknown;
        };
        capture("diskutil", &["list", &whole])
            .map_or(PartitionScheme::Unknown, |o| parse_macos_list(&o))
    } else if cfg!(target_os = "linux") {
        let Some(device) = crate::eject::linux_device(mount) else {
            return PartitionScheme::Unknown;
        };
        capture("lsblk", &["-no", "PTTYPE", "-s", &device])
            .map_or(PartitionScheme::Unknown, |o| parse_lsblk(&o))
    } else {
        PartitionScheme::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_reads_partition_style() {
        assert_eq!(parse_windows("MBR\r\n"), PartitionScheme::Mbr);
        assert_eq!(parse_windows("gpt\n"), PartitionScheme::Gpt);
        assert_eq!(parse_windows("RAW"), PartitionScheme::Unknown);
        assert_eq!(parse_windows(""), PartitionScheme::Unknown);
    }

    #[test]
    fn windows_script_needs_a_drive_letter() {
        assert_eq!(
            windows_script(r"g:\").unwrap(),
            "(Get-Partition -DriveLetter G | Get-Disk).PartitionStyle"
        );
        assert!(windows_script("/media/x").is_none());
    }

    #[test]
    fn lsblk_takes_first_filled_line() {
        // Partição (sem tipo) e depois o disco.
        assert_eq!(parse_lsblk("\ndos\n"), PartitionScheme::Mbr);
        assert_eq!(parse_lsblk("gpt\n"), PartitionScheme::Gpt);
        assert_eq!(parse_lsblk("\n\n"), PartitionScheme::Unknown);
        assert_eq!(parse_lsblk("atari\n"), PartitionScheme::Unknown);
    }

    #[test]
    fn macos_finds_whole_disk_and_scheme() {
        let info = "   Device Identifier:         disk4s1\n   Part of Whole:             disk4\n";
        assert_eq!(parse_macos_whole_disk(info).as_deref(), Some("disk4"));
        assert_eq!(parse_macos_whole_disk("nada"), None);
        let mbr = "/dev/disk4 (external, physical):\n   #:  TYPE NAME SIZE IDENTIFIER\n   0: FDisk_partition_scheme        *31.0 GB    disk4\n   1:       DOS_FAT_32 DJ              31.0 GB    disk4s1\n";
        assert_eq!(parse_macos_list(mbr), PartitionScheme::Mbr);
        let gpt = mbr.replace("FDisk_partition_scheme", "GUID_partition_scheme");
        assert_eq!(parse_macos_list(&gpt), PartitionScheme::Gpt);
        assert_eq!(parse_macos_list(""), PartitionScheme::Unknown);
    }

    #[test]
    fn only_gpt_warns() {
        assert!(PartitionScheme::Gpt.needs_warning());
        assert!(!PartitionScheme::Mbr.needs_warning());
        assert!(!PartitionScheme::Unknown.needs_warning());
        assert_eq!(PartitionScheme::Gpt.code(), "gpt");
    }

    #[test]
    fn detect_on_a_plain_folder_never_panics() {
        let dir = tempfile::tempdir().unwrap();
        let _ = detect(dir.path());
    }
}
