//! Sistema de módulos de automação (spec §13).
//!
//! Um módulo analisa faixas e produz **sugestões com confiança** (ou artefatos como
//! waveform). O núcleo não conhece "BPM" ou "gênero" em especial: tudo passa por
//! [`Module`]. Para criar um módulo novo:
//! 1. implemente [`Module`] num submódulo de `builtin`;
//! 2. registre em [`Registry::with_builtins`];
//! 3. adicione as chaves i18n `modulo-<id>-nome` e `modulo-<id>-descricao`.

pub mod builtin;

use serde::{Deserialize, Serialize};

/// Campo da faixa que um módulo pode sugerir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Title,
    Artist,
    Version,
    Genre,
    Bpm,
    Key,
    Energy,
    Lufs,
    Cue,
}

/// Custo relativo, usado pelo agendador para dosar paralelismo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cost {
    Light,
    Medium,
    Heavy,
}

/// Quando o módulo roda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    OnImport,
    OnDemand,
    OnGarimpoOpen,
}

/// Entrada que o módulo precisa; o runtime prepara uma vez e compartilha entre módulos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    /// Só metadados e caminho (barato, sem decodificar).
    Tags,
    /// PCM mono 22,05 kHz.
    PcmMono22k,
    /// PCM estéreo na taxa original.
    PcmFull,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Identificador estável, ex.: `bpm`. Vai para o banco e para o histórico.
    pub id: &'static str,
    /// Versão do algoritmo. Mudou → resultados antigos podem ser recalculados.
    pub version: &'static str,
    pub produces: &'static [Field],
    pub requires: &'static [Input],
    pub cost: Cost,
    pub triggers: &'static [Trigger],
    /// Precisa de internet? Módulos online ficam desligados por padrão.
    pub online: bool,
}

/// Valor sugerido, serializado como JSON no banco.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Text(String),
    Number(f64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub field: Field,
    pub value: Value,
    /// 0.0 ..= 1.0
    pub confidence: f32,
    pub alternatives: Vec<(Value, f32)>,
    /// Dados extras do módulo em JSON (ex.: o primeiro tempo do beatgrid), guardados como
    /// artefato da análise.
    pub details: Option<String>,
}

/// O que o módulo recebe sobre a faixa. Cresce conforme os módulos precisarem.
#[derive(Debug, Clone, Default)]
pub struct TrackView<'a> {
    pub file_name: &'a str,
    pub title: Option<&'a str>,
    pub artist: Option<&'a str>,
    /// PCM mono, se o manifesto pediu.
    pub pcm_mono: Option<&'a [f32]>,
    pub sample_rate: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("entrada ausente para o módulo {module}: {input:?}")]
    MissingInput { module: &'static str, input: Input },
    #[error("{0}")]
    Other(String),
}

/// Contrato de todo módulo de automação.
pub trait Module: Send + Sync {
    fn manifest(&self) -> &Manifest;
    fn analyze(&self, track: &TrackView<'_>) -> Result<Vec<Suggestion>, Error>;
}

/// Módulos disponíveis no processo.
#[derive(Default)]
pub struct Registry {
    modules: Vec<Box<dyn Module>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.modules.iter().map(|m| m.manifest().id))
            .finish()
    }
}

impl Registry {
    pub fn with_builtins() -> Self {
        let mut r = Self::default();
        r.register(Box::new(builtin::filename::FilenameParser));
        r.register(Box::new(builtin::bpm::BpmModule::default()));
        r.register(Box::new(builtin::key::KeyModule));
        r
    }

    pub fn register(&mut self, module: Box<dyn Module>) {
        self.modules.push(module);
    }

    pub fn get(&self, id: &str) -> Option<&dyn Module> {
        self.modules
            .iter()
            .find(|m| m.manifest().id == id)
            .map(AsRef::as_ref)
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn Module> {
        self.modules.iter().map(AsRef::as_ref)
    }
}
