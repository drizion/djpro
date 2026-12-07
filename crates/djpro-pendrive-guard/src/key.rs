//! Chave que assina o marcador do Pendrive DJPro.
//!
//! A chave é gerada na primeira preparação e fica na **pasta de dados do DJPro**, nunca no
//! pendrive: é ela que prova que o marcador foi gravado por este DJPro. Para trocar de computador
//! ou reinstalar, o DJ exporta a chave como texto e a importa no outro lado. Sem a chave, o
//! pendrive é recusado (spec §14.2.8).

use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::hex;

/// Tamanho da chave em bytes.
pub const KEY_LEN: usize = 32;
/// Nome do arquivo da chave dentro da pasta de dados.
pub const KEY_FILE: &str = "pendrive.key";
const EXPORT_PREFIX: &str = "DJPRO-KEY-1";

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("o sistema não forneceu aleatoriedade: {0}")]
    Random(String),
    #[error("texto de chave inválido")]
    BadFormat,
    #[error("a verificação da chave falhou: o texto foi copiado errado")]
    BadChecksum,
    #[error("já existe uma chave diferente neste computador")]
    Exists,
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl KeyError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Random(_) => "pendrive-key-random",
            Self::BadFormat => "pendrive-key-format",
            Self::BadChecksum => "pendrive-key-checksum",
            Self::Exists => "pendrive-key-exists",
            Self::Io(_) => "io",
        }
    }
}

/// A chave secreta. Não aparece em `Debug` nem em logs.
#[derive(Clone, PartialEq, Eq)]
pub struct PendriveKey([u8; KEY_LEN]);

impl fmt::Debug for PendriveKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PendriveKey({})", self.fingerprint())
    }
}

impl PendriveKey {
    /// Gera uma chave nova.
    ///
    /// # Errors
    ///
    /// Se o sistema não fornecer aleatoriedade.
    pub fn generate() -> Result<Self, KeyError> {
        let mut bytes = [0_u8; KEY_LEN];
        getrandom::fill(&mut bytes).map_err(|e| KeyError::Random(e.to_string()))?;
        Ok(Self(bytes))
    }

    /// Chave a partir de bytes conhecidos (testes e importação).
    #[must_use]
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Identificação curta e não secreta (8 caracteres) para o DJ reconhecer a chave na tela.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        let digest = Sha256::digest(self.0);
        hex::encode(&digest[..4])
    }

    /// Texto para guardar em lugar seguro: `DJPRO-KEY-1:<64 hex>:<8 hex de verificação>`.
    #[must_use]
    pub fn export_text(&self) -> String {
        format!(
            "{EXPORT_PREFIX}:{}:{}",
            hex::encode(&self.0),
            self.fingerprint()
        )
    }

    /// Lê o texto produzido por [`Self::export_text`].
    ///
    /// # Errors
    ///
    /// Se o formato não for o esperado ou a verificação não conferir.
    pub fn parse_export(text: &str) -> Result<Self, KeyError> {
        let mut parts = text.trim().split(':');
        let (Some(prefix), Some(body), Some(check), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(KeyError::BadFormat);
        };
        if prefix != EXPORT_PREFIX {
            return Err(KeyError::BadFormat);
        }
        let bytes: [u8; KEY_LEN] = hex::decode(body)
            .and_then(|v| v.try_into().ok())
            .ok_or(KeyError::BadFormat)?;
        let key = Self(bytes);
        if !key.fingerprint().eq_ignore_ascii_case(check) {
            return Err(KeyError::BadChecksum);
        }
        Ok(key)
    }
}

fn key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(KEY_FILE)
}

/// Lê a chave da pasta de dados, se existir.
///
/// # Errors
///
/// Se o arquivo existir mas não puder ser lido ou estiver corrompido.
pub fn load(data_dir: &Path) -> Result<Option<PendriveKey>, KeyError> {
    match std::fs::read_to_string(key_path(data_dir)) {
        Ok(text) => PendriveKey::parse_export(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Lê a chave ou gera e guarda uma nova (primeira preparação).
///
/// # Errors
///
/// Se não for possível ler, gerar ou gravar a chave.
pub fn load_or_create(data_dir: &Path) -> Result<PendriveKey, KeyError> {
    if let Some(key) = load(data_dir)? {
        return Ok(key);
    }
    let key = PendriveKey::generate()?;
    store(data_dir, &key)?;
    Ok(key)
}

/// Importa uma chave exportada (computador novo ou reinstalação).
///
/// Se já houver **outra** chave, recusa com [`KeyError::Exists`], a menos que `replace` seja
/// verdadeiro: trocar a chave faz os pendrives preparados com a antiga serem recusados.
///
/// # Errors
///
/// Texto inválido, chave diferente já existente (sem `replace`) ou erro de E/S.
pub fn import(data_dir: &Path, text: &str, replace: bool) -> Result<PendriveKey, KeyError> {
    let key = PendriveKey::parse_export(text)?;
    match load(data_dir)? {
        Some(current) if current == key => return Ok(key),
        Some(_) if !replace => return Err(KeyError::Exists),
        _ => {}
    }
    store(data_dir, &key)?;
    Ok(key)
}

fn store(data_dir: &Path, key: &PendriveKey) -> Result<(), KeyError> {
    std::fs::create_dir_all(data_dir)?;
    let path = key_path(data_dir);
    let tmp = data_dir.join(format!("{KEY_FILE}.tmp"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    file.write_all(key.export_text().as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_round_trip() {
        let key = PendriveKey::generate().unwrap();
        let back = PendriveKey::parse_export(&key.export_text()).unwrap();
        assert_eq!(key, back);
        assert_eq!(key.fingerprint().len(), 8);
        assert!(!format!("{key:?}").contains(&hex::encode(key.as_bytes())));
    }

    #[test]
    fn rejects_bad_text() {
        let key = PendriveKey::from_bytes([7; KEY_LEN]);
        let text = key.export_text();
        assert!(matches!(
            PendriveKey::parse_export("lixo"),
            Err(KeyError::BadFormat)
        ));
        assert!(matches!(
            PendriveKey::parse_export(&text.replace("DJPRO-KEY-1", "OUTRA")),
            Err(KeyError::BadFormat)
        ));
        // Um caractere trocado no corpo: a verificação não confere.
        let broken = text.replacen("07", "08", 1);
        assert!(matches!(
            PendriveKey::parse_export(&broken),
            Err(KeyError::BadChecksum)
        ));
        assert!(matches!(
            PendriveKey::parse_export(&format!("{text}:extra")),
            Err(KeyError::BadFormat)
        ));
    }

    #[test]
    fn load_or_create_keeps_the_same_key() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path()).unwrap().is_none());
        let first = load_or_create(dir.path()).unwrap();
        let second = load_or_create(dir.path()).unwrap();
        assert_eq!(first, second);
        assert_eq!(load(dir.path()).unwrap(), Some(first));
        assert!(!dir.path().join("pendrive.key.tmp").exists());
    }

    #[test]
    fn import_never_replaces_silently() {
        let dir = tempfile::tempdir().unwrap();
        let current = load_or_create(dir.path()).unwrap();
        let other = PendriveKey::from_bytes([9; KEY_LEN]);
        // A mesma chave é aceita sem mudar nada.
        assert_eq!(
            import(dir.path(), &current.export_text(), false).unwrap(),
            current
        );
        // Outra chave só entra com `replace`.
        let err = import(dir.path(), &other.export_text(), false).unwrap_err();
        assert_eq!(err.code(), "pendrive-key-exists");
        assert_eq!(load(dir.path()).unwrap(), Some(current));
        import(dir.path(), &other.export_text(), true).unwrap();
        assert_eq!(load(dir.path()).unwrap(), Some(other));
    }

    #[test]
    fn corrupted_key_file_is_an_error_not_a_new_key() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(KEY_FILE), "estragado").unwrap();
        assert!(load_or_create(dir.path()).is_err());
        // O arquivo estragado não é sobrescrito.
        assert_eq!(
            std::fs::read_to_string(dir.path().join(KEY_FILE)).unwrap(),
            "estragado"
        );
    }
}
