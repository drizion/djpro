//! Quantos trabalhos pesados rodam ao mesmo tempo, conforme a máquina e o disco.
//!
//! Dois limites diferentes: os **workers de CPU** (decodificar e calcular) e os **leitores de
//! disco** (quantos arquivos são lidos ao mesmo tempo). Num HD, vários leitores fazem o
//! cabeçote pular entre arquivos e a vazão despenca; um só, lendo em sequência, é o mais rápido.
//! Num SSD, mais leitores ajudam.

use std::path::Path;

use sysinfo::{DiskKind, Disks};

/// Memória reservada por faixa em análise (o andamento guarda a faixa inteira em mono).
pub(crate) const MEM_PER_WORKER: u64 = 512 * 1024 * 1024;
/// Teto de faixas analisadas ao mesmo tempo: acima disso o disco vira o gargalo.
pub(crate) const MAX_WORKERS: usize = 8;
/// Teto de leitores simultâneos num SSD.
const MAX_SSD_READERS: usize = 4;

/// Tipo de armazenamento de onde se lê.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiskClass {
    Ssd,
    /// HD, USB ou tipo desconhecido: tratado como disco mecânico, o caso seguro.
    Slow,
}

/// Quantas faixas analisar em paralelo, conforme a máquina: deixa um núcleo livre para a
/// interface e o resto do sistema, e não passa do que a memória livre comporta. Em PC fraco
/// (1–2 núcleos ou pouca memória) fica em 1, igual ao comportamento sequencial de antes.
pub(crate) fn workers_for(cores: usize, free_mem: Option<u64>) -> usize {
    let by_cpu = cores.saturating_sub(1).clamp(1, MAX_WORKERS);
    let by_mem = free_mem.map_or(MAX_WORKERS, |m| {
        usize::try_from(m / MEM_PER_WORKER).unwrap_or(MAX_WORKERS)
    });
    by_cpu.min(by_mem).max(1)
}

pub(crate) fn worker_count() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let free = sys.available_memory();
    workers_for(cores, (free > 0).then_some(free))
}

/// Leitores simultâneos: 1 em HD (leitura em sequência); em SSD, metade dos workers, de 2 a 4.
pub(crate) fn readers_for(class: DiskClass, workers: usize) -> usize {
    match class {
        DiskClass::Slow => 1,
        DiskClass::Ssd => (workers / 2).clamp(1, MAX_SSD_READERS),
    }
}

/// Classe do disco que guarda `path`: o ponto de montagem mais específico que o contém. Só
/// diz SSD quando o sistema afirma; o resto (inclusive HD em USB, que muitas vezes aparece como
/// desconhecido) conta como lento.
pub(crate) fn disk_class(path: &Path) -> DiskClass {
    let disks = Disks::new_with_refreshed_list();
    let kinds: Vec<(&Path, DiskKind)> = disks
        .list()
        .iter()
        .map(|d| (d.mount_point(), d.kind()))
        .collect();
    class_of(path, &kinds)
}

fn class_of(path: &Path, disks: &[(&Path, DiskKind)]) -> DiskClass {
    disks
        .iter()
        .filter(|(mount, _)| path.starts_with(mount))
        .max_by_key(|(mount, _)| mount.components().count())
        .map_or(DiskClass::Slow, |(_, kind)| match kind {
            DiskKind::SSD => DiskClass::Ssd,
            _ => DiskClass::Slow,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workers_adapt_to_cpu_and_memory() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert_eq!(workers_for(1, None), 1);
        assert_eq!(workers_for(2, Some(16 * GIB)), 1);
        assert_eq!(workers_for(4, Some(16 * GIB)), 3);
        assert_eq!(workers_for(32, Some(64 * GIB)), MAX_WORKERS);
        // Muitos núcleos, pouca memória: a memória manda.
        assert_eq!(workers_for(16, Some(GIB)), 2);
        assert_eq!(workers_for(16, Some(100)), 1);
    }

    #[test]
    fn hdd_reads_one_file_at_a_time_and_ssd_reads_more() {
        assert_eq!(readers_for(DiskClass::Slow, 7), 1);
        assert_eq!(readers_for(DiskClass::Ssd, 1), 1);
        assert_eq!(readers_for(DiskClass::Ssd, 4), 2);
        assert_eq!(readers_for(DiskClass::Ssd, 8), MAX_SSD_READERS);
    }

    #[test]
    fn the_most_specific_mount_decides_and_unknown_counts_as_slow() {
        let disks = [
            (Path::new("/"), DiskKind::SSD),
            (Path::new("/media/hd"), DiskKind::HDD),
            (Path::new("/media/usb"), DiskKind::Unknown(-1)),
        ];
        assert_eq!(
            class_of(Path::new("/home/dj/musicas"), &disks),
            DiskClass::Ssd
        );
        assert_eq!(
            class_of(Path::new("/media/hd/set/a.mp3"), &disks),
            DiskClass::Slow
        );
        assert_eq!(
            class_of(Path::new("/media/usb/a.mp3"), &disks),
            DiskClass::Slow
        );
        assert_eq!(class_of(Path::new("/outro"), &[]), DiskClass::Slow);
    }
}
