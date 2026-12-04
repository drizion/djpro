//! Identificadores fortemente tipados.
//!
//! Regra: nunca passar `i64`/`String` crus entre camadas; usar estes newtypes.
//! Ids de banco são `i64` (rowid do SQLite); ids que cruzam máquinas usam UUID v7.

use serde::{Deserialize, Serialize};

macro_rules! db_id {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, type = "number"))]
        pub struct $name(pub i64);
    };
}

db_id!(
    /// Faixa = um arquivo na biblioteca.
    TrackId
);
db_id!(
    /// Gravação = a mesma música em um ou mais arquivos (ver spec §7.4).
    RecordingId
);
db_id!(GenreId);
db_id!(
    /// Imagem de capa no cache da área (deduplicada pelo hash, spec §10.5).
    ArtworkId
);
db_id!(CueId);
db_id!(PlaylistId);
db_id!(
    /// Ação do histórico (lote atômico, spec §4.4).
    ActionId
);
db_id!(JobId);

/// Identificador estável da área de trabalho, gravado no `.djpro`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, type = "string"))]
pub struct WorkspaceId(pub uuid::Uuid);

impl WorkspaceId {
    pub fn new() -> Self {
        Self(uuid::Uuid::now_v7())
    }
}

impl Default for WorkspaceId {
    fn default() -> Self {
        Self::new()
    }
}
