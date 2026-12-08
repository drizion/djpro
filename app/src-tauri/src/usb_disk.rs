//! Quais discos o DJ pode escolher como destino do Pendrive DJPro (spec §14.2.8).
//!
//! Pendrives voltam como "removível" do sistema, mas HDs e SSDs externos em USB voltam como
//! "fixo". Por isso o filtro aceita removíveis **ou** discos no barramento USB. Nunca o disco do
//! sistema. Quem decide se o volume serve (FAT32/exFAT, rastros do Rekordbox) continua sendo a
//! guarda de pendrive; aqui só se decide o que aparece na lista.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use sysinfo::{Disk, Disks};

/// Discos que podem ser destino: removíveis ou em barramento USB, exceto o do sistema.
pub(crate) fn candidates(disks: &Disks) -> Vec<&Disk> {
    let list = disks.list();
    // Só consulta o barramento dos discos "fixos": removíveis já valem, e a consulta custa.
    let fixed: Vec<&Path> = list
        .iter()
        .filter(|d| !d.is_removable())
        .map(Disk::mount_point)
        .collect();
    let usb = usb_mounts(&fixed, list);
    list.iter()
        .filter(|d| !is_system_volume(d.mount_point()))
        .filter(|d| d.is_removable() || usb.contains(d.mount_point()))
        .collect()
}

/// Disco com esta raiz de montagem, se for um destino válido.
pub(crate) fn find<'a>(disks: &'a Disks, root: &Path) -> Option<&'a Disk> {
    candidates(disks)
        .into_iter()
        .find(|d| d.mount_point() == root)
}

/// Volume do sistema operacional: nunca é oferecido.
fn is_system_volume(mount: &Path) -> bool {
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let root = mount.to_string_lossy().to_ascii_uppercase();
        return root.trim_end_matches(['\\', '/']) == drive.to_ascii_uppercase();
    }
    mount == Path::new("/") || mount == Path::new("/System/Volumes/Data")
}

#[cfg(target_os = "windows")]
fn usb_mounts(fixed: &[&Path], _all: &[Disk]) -> BTreeSet<PathBuf> {
    use std::{os::windows::process::CommandExt, process::Command};
    if fixed.is_empty() {
        return BTreeSet::new();
    }
    // Sem `unsafe` (proibido no projeto): o PowerShell responde `Letra:BusType` por partição.
    let script = "Get-Partition | Where-Object DriveLetter | ForEach-Object { \
        $_.DriveLetter.ToString() + ':' + (Get-Disk -Number $_.DiskNumber).BusType }";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output();
    match out {
        Ok(o) => parse_windows_bus(&String::from_utf8_lossy(&o.stdout)),
        Err(e) => {
            tracing::warn!(error = %e, "não foi possível consultar o barramento dos discos");
            BTreeSet::new()
        }
    }
}

/// Linhas `I:USB` → raízes `I:\` dos discos em barramento USB.
#[cfg(any(target_os = "windows", test))]
fn parse_windows_bus(text: &str) -> BTreeSet<PathBuf> {
    text.lines()
        .filter_map(|l| l.trim().split_once(':'))
        .filter(|(letter, bus)| letter.len() == 1 && bus.trim().eq_ignore_ascii_case("usb"))
        .map(|(letter, _)| PathBuf::from(format!("{}:\\", letter.to_ascii_uppercase())))
        .collect()
}

#[cfg(target_os = "linux")]
fn usb_mounts(fixed: &[&Path], all: &[Disk]) -> BTreeSet<PathBuf> {
    all.iter()
        .filter(|d| fixed.contains(&d.mount_point()))
        .filter(|d| {
            let name = d.name().to_string_lossy().into_owned();
            let Some(dev) = name.strip_prefix("/dev/") else {
                return false;
            };
            std::fs::canonicalize(Path::new("/sys/class/block").join(dev))
                .is_ok_and(|p| sysfs_is_usb(&p))
        })
        .map(|d| d.mount_point().to_path_buf())
        .collect()
}

/// O caminho real do dispositivo no sysfs passa por um `usbN` quando ele está em barramento USB.
#[cfg(any(target_os = "linux", test))]
fn sysfs_is_usb(path: &Path) -> bool {
    path.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        s.strip_prefix("usb")
            .is_some_and(|n| n.chars().all(|ch| ch.is_ascii_digit()) && !n.is_empty())
    })
}

#[cfg(target_os = "macos")]
fn usb_mounts(fixed: &[&Path], _all: &[Disk]) -> BTreeSet<PathBuf> {
    fixed
        .iter()
        .filter(|m| {
            std::process::Command::new("diskutil")
                .arg("info")
                .arg(m)
                .output()
                .is_ok_and(|o| macos_is_usb(&String::from_utf8_lossy(&o.stdout)))
        })
        .map(|m| m.to_path_buf())
        .collect()
}

/// Saída de `diskutil info`: linha `Protocol: USB`.
#[cfg(any(target_os = "macos", test))]
fn macos_is_usb(text: &str) -> bool {
    text.lines().any(|l| {
        l.split_once(':')
            .is_some_and(|(k, v)| k.trim() == "Protocol" && v.trim() == "USB")
    })
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn usb_mounts(_fixed: &[&Path], _all: &[Disk]) -> BTreeSet<PathBuf> {
    BTreeSet::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_lists_only_usb_drive_letters() {
        let set = parse_windows_bus("C:SATA\r\nI:USB\r\nd:usb\r\nE:NVMe\r\nlixo\r\n");
        let v: Vec<_> = set
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(v, ["D:\\", "I:\\"]);
    }

    #[test]
    fn sysfs_path_through_usb_bus_is_usb() {
        let usb = Path::new(
            "/sys/devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0/block/sdb/sdb1",
        );
        let sata = Path::new(
            "/sys/devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0/block/sda/sda1",
        );
        assert!(sysfs_is_usb(usb));
        assert!(!sysfs_is_usb(sata));
    }

    #[test]
    fn macos_reads_protocol_line() {
        assert!(macos_is_usb(
            "   Device Node: /dev/disk4s1\n   Protocol:                  USB\n"
        ));
        assert!(!macos_is_usb("   Protocol:                  PCI-Express\n"));
    }

    #[test]
    fn system_volume_is_never_offered() {
        if cfg!(windows) {
            assert!(is_system_volume(Path::new("C:\\")));
        } else {
            assert!(is_system_volume(Path::new("/")));
        }
        assert!(!is_system_volume(Path::new("/media/hd")));
    }
}
