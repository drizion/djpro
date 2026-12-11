//! Ejeção segura do pendrive (spec §14.2.8): depois de gravar e descarregar, pede ao sistema para
//! **desmontar/ejetar** o volume. Só quando o sistema confirma o DJ pode retirar o pendrive.
//!
//! Onde o sistema não oferece como ejetar (ou a ejeção falha, por exemplo porque outro programa
//! está usando o pendrive), o resultado diz isso e o DJ usa a ejeção do próprio sistema.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// Resultado do pedido de ejeção.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EjectOutcome {
    /// O sistema ejetou: o volume não está mais montado.
    Ejected,
    /// Este sistema não oferece como ejetar daqui; o DJ ejeta pelo sistema.
    Unsupported,
    /// O sistema recusou ou não terminou (por exemplo, volume em uso).
    Failed(String),
}

impl EjectOutcome {
    /// Código estável para a UI.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Ejected => "ejected",
            Self::Unsupported => "unsupported",
            Self::Failed(_) => "failed",
        }
    }
}

/// Um comando a executar: programa e argumentos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cmd {
    pub program: &'static str,
    pub args: Vec<String>,
}

/// Letra da unidade (`G:`) de um caminho do Windows como `G:\`.
fn drive_letter(mount: &str) -> Option<String> {
    let mut chars = mount.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    (chars.next() == Some(':')).then(|| format!("{}:", letter.to_ascii_uppercase()))
}

/// Comando de ejeção no Windows: o mesmo verbo "Ejetar" do Explorador.
pub(crate) fn windows_command(mount: &str) -> Option<Cmd> {
    let drive = drive_letter(mount)?;
    let script = format!(
        "(New-Object -comObject Shell.Application).Namespace(17).ParseName('{drive}').InvokeVerb('Eject')"
    );
    Some(Cmd {
        program: "powershell",
        args: vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
            script,
        ],
    })
}

/// Comando de ejeção no macOS.
pub(crate) fn macos_command(mount: &str) -> Cmd {
    Cmd {
        program: "diskutil",
        args: vec!["eject".into(), mount.to_owned()],
    }
}

/// Comando de ejeção no Linux: `udisksctl unmount` pelo dispositivo, se conhecido.
pub(crate) fn linux_command(device: &str) -> Cmd {
    Cmd {
        program: "udisksctl",
        args: vec!["unmount".into(), "--block-device".into(), device.to_owned()],
    }
}

/// `Err(None)`: o programa não existe neste sistema; `Err(Some(motivo))`: ele recusou.
fn run(cmd: &Cmd) -> Result<(), Option<String>> {
    match Command::new(cmd.program).args(&cmd.args).output() {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(Some(String::from_utf8_lossy(&out.stderr).trim().to_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(None),
        Err(e) => Err(Some(e.to_string())),
    }
}

/// Espera o ponto de montagem sumir (ou até `limit`).
fn wait_unmounted(mount: &Path, limit: Duration) -> bool {
    let start = Instant::now();
    loop {
        if !mount.exists() || !is_mounted(mount) {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// No Linux, uma pasta de montagem desmontada ainda existe; confere em `/proc/mounts`.
fn is_mounted(mount: &Path) -> bool {
    match std::fs::read_to_string("/proc/mounts") {
        Ok(text) => {
            let wanted = mount.to_string_lossy();
            let wanted = wanted.trim_end_matches('/');
            text.lines()
                .filter_map(|l| l.split_whitespace().nth(1))
                .any(|m| m.replace("\\040", " ").trim_end_matches('/') == wanted)
        }
        // Sem `/proc/mounts` (Windows, macOS): o desaparecimento da pasta é o sinal.
        Err(_) => true,
    }
}

/// Dispositivo de bloco de um ponto de montagem (Linux).
pub(crate) fn linux_device(mount: &Path) -> Option<String> {
    let out = Command::new("findmnt")
        .args(["-n", "-o", "SOURCE", "--target"])
        .arg(mount)
        .output()
        .ok()?;
    let device = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && device.starts_with("/dev/")).then_some(device)
}

/// Pede ao sistema para ejetar o volume montado em `mount`. Chame **depois** de a gravação estar
/// descarregada e de nenhum arquivo do pendrive estar aberto.
#[must_use]
pub fn eject(mount: &Path) -> EjectOutcome {
    let text = mount.to_string_lossy().into_owned();
    let cmd = if cfg!(windows) {
        match windows_command(&text) {
            Some(c) => c,
            None => return EjectOutcome::Unsupported,
        }
    } else if cfg!(target_os = "macos") {
        macos_command(&text)
    } else if cfg!(target_os = "linux") {
        match linux_device(mount) {
            Some(device) => linux_command(&device),
            None => return EjectOutcome::Unsupported,
        }
    } else {
        return EjectOutcome::Unsupported;
    };
    match run(&cmd) {
        Err(None) => EjectOutcome::Unsupported,
        Err(Some(reason)) => EjectOutcome::Failed(reason),
        Ok(()) => {
            if wait_unmounted(mount, Duration::from_secs(8)) {
                EjectOutcome::Ejected
            } else {
                EjectOutcome::Failed("o volume continua montado".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_command_ejects_the_drive_letter() {
        let cmd = windows_command(r"g:\").unwrap();
        assert_eq!(cmd.program, "powershell");
        assert!(cmd.args.last().unwrap().contains("ParseName('G:')"));
        assert!(cmd.args.last().unwrap().contains("InvokeVerb('Eject')"));
        assert!(windows_command("/media/x").is_none());
    }

    #[test]
    fn unix_commands_name_the_volume() {
        assert_eq!(macos_command("/Volumes/DJ").args, ["eject", "/Volumes/DJ"]);
        assert_eq!(
            linux_command("/dev/sdb1").args,
            ["unmount", "--block-device", "/dev/sdb1"]
        );
    }

    #[test]
    fn outcome_codes_are_stable() {
        assert_eq!(EjectOutcome::Ejected.code(), "ejected");
        assert_eq!(EjectOutcome::Unsupported.code(), "unsupported");
        assert_eq!(EjectOutcome::Failed("x".into()).code(), "failed");
    }
}
