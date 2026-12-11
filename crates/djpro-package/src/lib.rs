//! Pacote portátil `.djpropack` (spec §7.10).
//!
//! Um arquivo ZIP que leva a biblioteca para outro computador sem reanalisar: o manifesto
//! (assinaturas, metadados, cues, grade e sugestões, §7.8), as playlists, a configuração da área
//! de trabalho sem caminhos do computador de origem e, na variante **completa**, as músicas.
//!
//! Regras:
//! - exportar **só lê** a biblioteca e os arquivos de música; o pacote é gravado em um arquivo
//!   temporário, descarregado (`fsync`) e só então renomeado; nunca sobrescreve um pacote existente;
//! - importar nunca sobrescreve arquivo: música com nome ocupado ganha ` (2)`; já existe igual
//!   (mesmo tamanho) é reaproveitada, então refazer a importação não duplica;
//! - nomes dentro do ZIP nunca saem da pasta de destino (`..`, caminho absoluto);
//! - músicas são lidas e gravadas **uma por vez, em ordem de caminho** (spec §13.5).

mod error;
mod read;
mod write;

pub use error::{Error, Result};
pub use read::{Applied, ExtractReport, Package, Placed, apply, extract_audio, locate_placed};
pub use write::{ExportOptions, export};

use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "djpro-package";
pub const VERSION: u32 = 1;
/// Extensão do pacote (sem o ponto). Diferente de `.djpro`, que é só a configuração.
pub const EXTENSION: &str = "djpropack";

pub(crate) const HEADER: &str = "pacote.json";
pub(crate) const MANIFEST: &str = "manifesto.json";
pub(crate) const PLAYLISTS: &str = "playlists.json";
pub(crate) const WORKSPACE: &str = "workspace.toml";

/// O que o pacote leva.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    /// Só as análises (leve): as músicas precisam estar no computador novo.
    Analyses,
    /// Análises e músicas.
    Full,
}

/// Uma música dentro do pacote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioFile {
    /// Índice da entrada no manifesto.
    pub entry: usize,
    /// Nome da pasta de origem (a pasta da biblioteca de onde a faixa veio).
    pub source: String,
    /// Caminho relativo à pasta de origem, com `/`.
    pub rel_path: String,
    pub size: u64,
}

/// Resumo do pacote, lido sem abrir o resto (a tela mostra antes de importar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub format: String,
    pub version: u32,
    pub created_at: i64,
    pub app_version: String,
    pub variant: Variant,
    pub workspace_name: String,
    /// Faixas com análises no pacote.
    pub tracks: usize,
    /// Faixas que ficaram de fora por não terem assinatura (rode "Analisar áudio" e exporte de novo).
    pub without_signature: usize,
    pub playlists: usize,
    /// Pastas da biblioteca de origem e quantas faixas vieram de cada.
    pub sources: Vec<SourceInfo>,
    /// Músicas dentro do pacote (vazio na variante só análises).
    #[serde(default)]
    pub audio: Vec<AudioFile>,
    /// Faixas que deveriam ir mas cujo arquivo não pôde ser lido (ausente, sem permissão).
    #[serde(default)]
    pub audio_failed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceInfo {
    pub name: String,
    pub tracks: usize,
}

impl Header {
    /// Total de bytes de música no pacote.
    #[must_use]
    pub fn audio_bytes(&self) -> u64 {
        self.audio.iter().map(|a| a.size).sum()
    }
}
