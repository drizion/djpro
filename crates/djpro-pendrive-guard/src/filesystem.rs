//! Sistemas de arquivos aceitos no Pendrive DJPro: FAT32 e exFAT (spec §14.2.8).
//!
//! O DJPro **nunca formata**. Quem chama descobre o nome do sistema de arquivos do volume (o
//! sistema operacional informa) e este módulo diz se serve.

/// Sistema de arquivos de um volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSystem {
    /// FAT32. Linux (`vfat`) e macOS (`msdos`) não distinguem FAT16 de FAT32: na prática, um
    /// pendrive com FAT16 tem menos de 4 GB e é recusado pelo tamanho antes de chegar aqui.
    Fat32,
    ExFat,
    /// Qualquer outro, com o nome informado.
    Other(String),
}

impl FileSystem {
    /// Interpreta o nome informado pelo sistema operacional (`FAT32`, `vfat`, `exFAT`, `NTFS`…).
    #[must_use]
    pub fn parse(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "fat32" | "vfat" | "msdos" => Self::Fat32,
            "exfat" => Self::ExFat,
            _ => Self::Other(name.trim().to_owned()),
        }
    }

    /// FAT32 e exFAT servem; qualquer outro é recusado.
    #[must_use]
    pub fn is_supported(&self) -> bool {
        matches!(self, Self::Fat32 | Self::ExFat)
    }

    /// Maior arquivo que o sistema de arquivos aceita, se houver limite (FAT32: 4 GiB − 1 byte).
    #[must_use]
    pub fn max_file_size(&self) -> Option<u64> {
        match self {
            Self::Fat32 => Some(u64::from(u32::MAX)),
            Self::ExFat | Self::Other(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_used_by_each_os() {
        for name in ["FAT32", "vfat", "msdos", " Fat32 "] {
            assert_eq!(FileSystem::parse(name), FileSystem::Fat32, "{name}");
        }
        assert_eq!(FileSystem::parse("exFAT"), FileSystem::ExFat);
        assert_eq!(FileSystem::parse("NTFS"), FileSystem::Other("NTFS".into()));
        assert!(!FileSystem::parse("NTFS").is_supported());
        assert!(!FileSystem::parse("").is_supported());
    }

    #[test]
    fn fat32_limits_file_size() {
        assert_eq!(FileSystem::Fat32.max_file_size(), Some(4_294_967_295));
        assert_eq!(FileSystem::ExFat.max_file_size(), None);
    }
}
