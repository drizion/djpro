//! Área de trabalho: o arquivo `.djpro` (só configuração, TOML) e a pasta de cache ao lado.
//!
//! Spec §5. Regras:
//! - o `.djpro` guarda **apenas configuração**, nunca dados de áudio ou índice;
//! - gravação sempre atômica (arquivo temporário + rename);
//! - caminhos de fontes relativos ao `.djpro` quando possível (portabilidade);
//! - `Nome.djpro.d/` guarda o cache reconstruível (banco, miniaturas, backups).

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{Error, Result, ids::WorkspaceId, model::AudioFormat};

/// Extensão do arquivo de área de trabalho.
pub const EXTENSION: &str = "djpro";
/// Versão atual do formato. Aumentar exige um passo novo em [`migrate`].
pub const FORMAT_VERSION: u32 = 1;

/// Conteúdo do arquivo `.djpro`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceConfig {
    pub workspace: WorkspaceMeta,
    #[serde(default)]
    pub sources: Vec<SourceConfig>,
    #[serde(default)]
    pub conversion: ConversionConfig,
    #[serde(default)]
    pub genres: GenresConfig,
    /// Configuração por módulo de automação (`bpm`, `genre`...). Cada módulo valida a sua.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub modules: BTreeMap<String, toml::Table>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceMeta {
    pub format_version: u32,
    pub id: WorkspaceId,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub created_at: Timestamp,
    pub locale: String,
    pub theme: String,
}

/// Pasta de músicas a escanear.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SourceConfig {
    /// Relativo ao `.djpro` quando possível; absoluto caso contrário (ex.: outra unidade).
    pub path: PathBuf,
    /// Último caminho absoluto conhecido, usado para reconectar pastas (spec §5.3).
    pub absolute_hint: Option<PathBuf>,
    #[serde(default = "yes")]
    pub recursive: bool,
    #[serde(default = "default_formats")]
    pub include: Vec<AudioFormat>,
    #[serde(default)]
    pub exclude_globs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConversionConfig {
    pub preset: String,
    pub apply_to: Vec<AudioFormat>,
    pub keep_original: bool,
}

impl Default for ConversionConfig {
    /// Padrão da spec §8.1: todas as WAV → MP3 320 compatível com XDJ, mantendo o original.
    fn default() -> Self {
        Self {
            preset: "xdj-mp3-320".into(),
            apply_to: vec![AudioFormat::Wav],
            keep_original: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct GenresConfig {
    #[serde(default)]
    pub favorites: Vec<String>,
}

fn yes() -> bool {
    true
}

fn default_formats() -> Vec<AudioFormat> {
    AudioFormat::ALL.to_vec()
}

/// Área de trabalho aberta: configuração + onde ela está no disco.
#[derive(Debug, Clone)]
pub struct Workspace {
    file: PathBuf,
    pub config: WorkspaceConfig,
}

impl Workspace {
    /// Cria um `.djpro` novo. Falha se o arquivo já existir.
    pub fn create(file: impl AsRef<Path>, name: impl Into<String>) -> Result<Self> {
        let file = with_extension_checked(file.as_ref())?;
        if file.exists() {
            return Err(Error::io(
                &file,
                std::io::Error::new(std::io::ErrorKind::AlreadyExists, "arquivo já existe"),
            ));
        }
        let config = WorkspaceConfig {
            workspace: WorkspaceMeta {
                format_version: FORMAT_VERSION,
                id: WorkspaceId::new(),
                name: name.into(),
                created_at: Timestamp::now(),
                locale: "pt-BR".into(),
                theme: "estudio-escuro".into(),
            },
            sources: Vec::new(),
            conversion: ConversionConfig::default(),
            genres: GenresConfig::default(),
            modules: BTreeMap::new(),
        };
        let ws = Self { file, config };
        ws.save()?;
        tracing::info!(file = %ws.file.display(), "área de trabalho criada");
        Ok(ws)
    }

    /// Abre um `.djpro` existente, migrando formatos antigos.
    pub fn open(file: impl AsRef<Path>) -> Result<Self> {
        let file = with_extension_checked(file.as_ref())?;
        let text = fs::read_to_string(&file).map_err(|e| Error::io(&file, e))?;
        let config = parse(&text).map_err(|e| match e {
            ParseError::Toml(source) => Error::WorkspaceParse {
                path: file.clone(),
                source,
            },
            ParseError::Other(e) => e,
        })?;
        Ok(Self { file, config })
    }

    /// Grava de forma atômica: escreve `<arquivo>.tmp` e renomeia por cima.
    pub fn save(&self) -> Result<()> {
        let text = toml::to_string_pretty(&self.config)?;
        let tmp = self.file.with_extension(format!("{EXTENSION}.tmp"));
        {
            let mut f = fs::File::create(&tmp).map_err(|e| Error::io(&tmp, e))?;
            f.write_all(text.as_bytes())
                .map_err(|e| Error::io(&tmp, e))?;
            f.sync_all().map_err(|e| Error::io(&tmp, e))?;
        }
        fs::rename(&tmp, &self.file).map_err(|e| Error::io(&self.file, e))
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Pasta onde o `.djpro` está; base dos caminhos relativos.
    pub fn base_dir(&self) -> &Path {
        self.file.parent().unwrap_or_else(|| Path::new("."))
    }

    /// `Nome.djpro.d/`: cache reconstruível (banco, miniaturas, backups). Criada sob demanda.
    pub fn cache_dir(&self) -> PathBuf {
        let mut name = self.file.file_name().unwrap_or_default().to_os_string();
        name.push(".d");
        self.file.with_file_name(name)
    }

    /// Adiciona uma pasta de músicas, guardando o caminho relativo quando possível.
    pub fn add_source(&mut self, folder: impl AsRef<Path>) -> &SourceConfig {
        let abs = folder.as_ref().to_path_buf();
        // Relativos usam `/` em qualquer SO, para o mesmo .djpro abrir no Windows, macOS e Linux.
        let path = relative_to(&abs, self.base_dir()).map_or_else(
            || abs.clone(),
            |rel| PathBuf::from(rel.to_string_lossy().replace('\\', "/")),
        );
        self.config.sources.push(SourceConfig {
            path,
            absolute_hint: Some(abs),
            recursive: true,
            include: default_formats(),
            exclude_globs: Vec::new(),
        });
        let last = self.config.sources.len() - 1;
        &self.config.sources[last]
    }

    /// Caminho absoluto de uma fonte, resolvido a partir do `.djpro`.
    pub fn resolve_source(&self, source: &SourceConfig) -> PathBuf {
        if source.path.is_absolute() {
            source.path.clone()
        } else {
            self.base_dir().join(&source.path)
        }
    }
}

enum ParseError {
    Toml(toml::de::Error),
    Other(Error),
}

fn parse(text: &str) -> Result<WorkspaceConfig, ParseError> {
    let mut value: toml::Table = toml::from_str(text).map_err(ParseError::Toml)?;
    migrate(&mut value).map_err(ParseError::Other)?;
    value.try_into().map_err(ParseError::Toml)
}

/// Migra o TOML cru até [`FORMAT_VERSION`]. Cada versão nova adiciona um passo aqui.
fn migrate(value: &mut toml::Table) -> Result<()> {
    let found = value
        .get("workspace")
        .and_then(|w| w.get("format_version"))
        .and_then(toml::Value::as_integer)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(FORMAT_VERSION);
    if found > FORMAT_VERSION {
        return Err(Error::UnsupportedFormat {
            found,
            supported: FORMAT_VERSION,
        });
    }
    // Ainda não existem versões antigas para migrar.
    Ok(())
}

fn with_extension_checked(path: &Path) -> Result<PathBuf> {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case(EXTENSION) => Ok(path.to_path_buf()),
        _ => Err(Error::InvalidExtension(path.to_path_buf())),
    }
}

/// Tira `.` e resolve `..` só pelo texto do caminho, sem tocar o disco.
///
/// Os caminhos relativos do `.djpro` (ex.: `../musicas`) viram `C:\Sets\..\musicas` ao serem
/// juntados à pasta do arquivo. O SO entende, mas o protocolo `asset:` do Tauri recusa qualquer
/// caminho com `..` (proteção contra sair da pasta liberada). Quem entrega um caminho a esse
/// protocolo deve limpá-lo antes. Um `..` que sobe além da raiz é descartado, como o SO faz.
///
/// Não mexemos no caminho guardado no banco (`source.root_path`): ele identifica a pasta e mudar o
/// texto criaria uma segunda fonte para a mesma pasta nas bibliotecas já existentes.
#[must_use]
pub fn clean_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                // Na raiz (`C:\`, `/`) não há o que subir.
                Some(Component::RootDir | Component::Prefix(_)) => {}
                // Caminho relativo que começa subindo: o `..` precisa ficar.
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Caminho de `target` relativo a `base`, se ambos tiverem a mesma raiz (mesma unidade).
fn relative_to(target: &Path, base: &Path) -> Option<PathBuf> {
    let t: Vec<Component<'_>> = target.components().collect();
    let b: Vec<Component<'_>> = base.components().collect();
    if t.first() != b.first() {
        return None; // unidades diferentes no Windows, ou relativo × absoluto
    }
    let common = t.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &t[common..] {
        out.push(c.as_os_str());
    }
    Some(if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn create_save_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Sets 2026.djpro");
        let mut ws = Workspace::create(&file, "Sets 2026").unwrap();
        ws.add_source(dir.path().join("Musicas"));
        ws.save().unwrap();

        let reopened = Workspace::open(&file).unwrap();
        assert_eq!(reopened.config, ws.config);
        assert_eq!(reopened.config.sources[0].path, PathBuf::from("Musicas"));

        ws.add_source(dir.path().join("Packs").join("2025"));
        assert_eq!(ws.config.sources[1].path, PathBuf::from("Packs/2025"));
        assert_eq!(reopened.cache_dir(), dir.path().join("Sets 2026.djpro.d"));
    }

    #[test]
    fn refuses_to_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.djpro");
        Workspace::create(&file, "a").unwrap();
        assert!(matches!(
            Workspace::create(&file, "a"),
            Err(Error::Io { .. })
        ));
    }

    #[test]
    fn rejects_wrong_extension() {
        assert!(matches!(
            Workspace::open("x.txt"),
            Err(Error::InvalidExtension(_))
        ));
    }

    #[test]
    fn rejects_newer_format() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.djpro");
        let ws = Workspace::create(&file, "a").unwrap();
        let text = fs::read_to_string(ws.file())
            .unwrap()
            .replace("format_version = 1", "format_version = 99");
        fs::write(&file, text).unwrap();
        assert!(matches!(
            Workspace::open(&file),
            Err(Error::UnsupportedFormat { found: 99, .. })
        ));
    }

    #[test]
    fn clean_path_resolves_parent_and_current_dirs() {
        assert_eq!(
            clean_path(Path::new("/dj/sets/../musicas/./a.mp3")),
            PathBuf::from("/dj/musicas/a.mp3")
        );
        assert_eq!(clean_path(Path::new("/dj/a/b/../..")), PathBuf::from("/dj"));
        // Subir além da raiz é descartado, como faz o SO.
        assert_eq!(clean_path(Path::new("/../a")), PathBuf::from("/a"));
        // Caminho relativo que começa subindo mantém todos os `..`.
        assert_eq!(
            clean_path(Path::new("../../musicas/./x")),
            PathBuf::from("../../musicas/x")
        );
        assert_eq!(clean_path(Path::new("a/../b")), PathBuf::from("b"));
        // Um caminho já limpo não muda.
        assert_eq!(
            clean_path(Path::new("/dj/a.mp3")),
            PathBuf::from("/dj/a.mp3")
        );
    }

    #[cfg(windows)]
    #[test]
    fn clean_path_keeps_windows_drive() {
        assert_eq!(
            clean_path(Path::new(r"C:\Users\ana\Sets\..\musicas\a.mp3")),
            PathBuf::from(r"C:\Users\ana\musicas\a.mp3")
        );
        // Raiz guardada no banco com `/` e `\` misturados, como o escaneamento a grava.
        assert_eq!(
            clean_path(Path::new(r"C:/Users/ana/Sets/../musicas\Sub/a.mp3")),
            PathBuf::from(r"C:\Users\ana\musicas\Sub\a.mp3")
        );
        assert_eq!(clean_path(Path::new(r"C:\..\a")), PathBuf::from(r"C:\a"));
    }

    #[test]
    fn relative_paths() {
        let base = Path::new("/dj/sets");
        assert_eq!(
            relative_to(Path::new("/dj/musicas"), base),
            Some(PathBuf::from("../musicas"))
        );
        assert_eq!(
            relative_to(Path::new("/dj/sets/a"), base),
            Some(PathBuf::from("a"))
        );
    }
}
