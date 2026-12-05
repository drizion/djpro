//! Integrações com softwares de DJ (spec §14).
//!
//! Cada software implementa [`DjSoftware`]. O Rekordbox (via XML) está implementado, mas
//! recolhido atrás de [`REKORDBOX_LIBERADO`] até o novo fluxo (spec §14.2); todos aparecem
//! na UI como "Em breve".

pub mod rekordbox;
pub mod rekordbox_import;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Available,
    ComingSoon,
}

/// O que a integração sabe fazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct Capabilities {
    pub import: bool,
    pub export: bool,
    pub playlists: bool,
    pub cues: bool,
}

/// Resumo exibido na tela de Integrações.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub id: &'static str,
    pub name: &'static str,
    pub status: Status,
    pub capabilities: Capabilities,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("arquivo inválido: {0}")]
    Parse(String),
    #[error("integração ainda não disponível: {0}")]
    NotAvailable(&'static str),
}

/// Contrato de uma integração. Import/export entram aqui conforme forem implementados.
pub trait DjSoftware: Send + Sync {
    fn info(&self) -> Info;
}

macro_rules! coming_soon {
    ($ty:ident, $id:literal, $name:literal) => {
        #[derive(Debug, Default, Clone, Copy)]
        pub struct $ty;
        impl DjSoftware for $ty {
            fn info(&self) -> Info {
                Info {
                    id: $id,
                    name: $name,
                    status: Status::ComingSoon,
                    capabilities: Capabilities::default(),
                }
            }
        }
    };
}

/// Rekordbox via `rekordbox.xml` (importar e exportar).
///
/// A implementação existe, mas a integração está **recolhida** ("Em breve") até o novo fluxo
/// seguro da spec §14.2 ser construído. Enquanto `false`, a UI não oferece importar nem gerar XML.
pub const REKORDBOX_LIBERADO: bool = false;

#[derive(Debug, Default, Clone, Copy)]
pub struct Rekordbox;

impl DjSoftware for Rekordbox {
    fn info(&self) -> Info {
        Info {
            id: "rekordbox",
            name: "Rekordbox",
            status: if REKORDBOX_LIBERADO {
                Status::Available
            } else {
                Status::ComingSoon
            },
            capabilities: Capabilities {
                import: true,
                export: true,
                playlists: true,
                cues: true,
            },
        }
    }
}

coming_soon!(Serato, "serato", "Serato DJ");
coming_soon!(VirtualDj, "virtualdj", "VirtualDJ");
coming_soon!(EngineDj, "engine-dj", "Engine DJ");
coming_soon!(Traktor, "traktor", "Traktor");

/// Todas as integrações, na ordem exibida na UI.
pub fn all() -> Vec<Box<dyn DjSoftware>> {
    vec![
        Box::new(Rekordbox),
        Box::new(Serato),
        Box::new(VirtualDj),
        Box::new(EngineDj),
        Box::new(Traktor),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rekordbox_status_follows_the_release_flag() {
        let available: Vec<_> = all()
            .iter()
            .map(|s| s.info())
            .filter(|i| i.status == Status::Available)
            .collect();
        if REKORDBOX_LIBERADO {
            assert_eq!(available.len(), 1);
            assert_eq!(available[0].id, "rekordbox");
        } else {
            assert!(
                available.is_empty(),
                "nenhuma integração fica disponível enquanto o Rekordbox está recolhido"
            );
        }
    }
}
