//! Vocabulário do histórico de modificações (spec §4.4).
//!
//! Toda mudança de estado vira uma **ação** (lote atômico) com a lista de alterações.
//! Isso permite desfazer qualquer coisa e consultar o histórico de cada arquivo.
//! A persistência fica em `djpro-db`; aqui ficam só os tipos comuns.

use serde::{Deserialize, Serialize};

/// Quem originou a ação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum Origin {
    User,
    Garimpo,
    /// Módulo de automação, ex.: `bpm`.
    Module(String),
    /// Integração, ex.: `rekordbox`.
    Integration(String),
    /// Mudança feita fora do app, detectada no escaneamento.
    External,
}

impl Origin {
    /// Forma compacta gravada no banco: `user`, `module:bpm`, `integration:rekordbox`...
    pub fn to_db(&self) -> String {
        match self {
            Self::User => "user".into(),
            Self::Garimpo => "garimpo".into(),
            Self::Module(id) => format!("module:{id}"),
            Self::Integration(id) => format!("integration:{id}"),
            Self::External => "external".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum ActionKind {
    Metadata,
    Genre,
    Cue,
    TagWrite,
    FileOp,
    Playlist,
    Config,
    External,
}

impl ActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Metadata => "metadata",
            Self::Genre => "genre",
            Self::Cue => "cue",
            Self::TagWrite => "tag_write",
            Self::FileOp => "file_op",
            Self::Playlist => "playlist",
            Self::Config => "config",
            Self::External => "external",
        }
    }
}

/// Entidade afetada por uma alteração.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum Entity {
    Track,
    Recording,
    Genre,
    Cue,
    Playlist,
    Config,
}

impl Entity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Recording => "recording",
            Self::Genre => "genre",
            Self::Cue => "cue",
            Self::Playlist => "playlist",
            Self::Config => "config",
        }
    }
}

/// Uma alteração individual dentro de uma ação. Valores em JSON (texto) para cobrir qualquer campo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Change {
    pub entity: Entity,
    pub entity_id: i64,
    pub field: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
}
