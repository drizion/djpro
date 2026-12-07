//! O marcador do Pendrive DJPro: `.djpro/pendrive.json`, assinado com a chave do DJPro.
//!
//! A assinatura (HMAC-SHA256) cobre formato, id, versão do DJPro e data. Editar qualquer campo à
//! mão invalida a assinatura; um marcador criado por outro DJPro (outra chave) também não confere.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

use crate::hex;
use crate::key::PendriveKey;

/// Pasta única do DJPro na raiz do pendrive.
pub const DJPRO_DIR: &str = ".djpro";
/// Arquivo do marcador dentro de [`DJPRO_DIR`].
pub const MARKER_FILE: &str = "pendrive.json";
/// Versão do formato do marcador.
pub const MARKER_FORMAT: u32 = 1;

const CONTEXT: &str = "djpro-pendrive-marker";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum MarkerError {
    #[error("marcador ilegível")]
    Unreadable,
    #[error("formato de marcador desconhecido: {0}")]
    UnsupportedFormat(u32),
    #[error("a assinatura do marcador não confere")]
    BadSignature,
    #[error("campo inválido no marcador")]
    BadField,
}

impl MarkerError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unreadable => "pendrive-marker-unreadable",
            Self::UnsupportedFormat(_) => "pendrive-marker-format",
            Self::BadSignature => "pendrive-marker-signature",
            Self::BadField => "pendrive-marker-field",
        }
    }
}

/// O que o marcador diz do pendrive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    /// UUID aleatório do pendrive.
    pub id: String,
    /// Versão do DJPro que preparou o pendrive.
    pub djpro_version: String,
    /// `AAAA-MM-DD`.
    pub created: String,
}

#[derive(Serialize, Deserialize)]
struct MarkerFile {
    format: u32,
    id: String,
    djpro_version: String,
    created: String,
    signature: String,
}

impl Marker {
    /// Marcador novo, com id aleatório (UUID v7).
    #[must_use]
    pub fn new(djpro_version: &str, created: &str) -> Self {
        Self {
            id: Uuid::now_v7().to_string(),
            djpro_version: djpro_version.to_owned(),
            created: created.to_owned(),
        }
    }

    fn payload(&self, format: u32) -> String {
        format!(
            "{CONTEXT}\n{format}\n{}\n{}\n{}",
            self.id, self.djpro_version, self.created
        )
    }

    fn mac(&self, key: &PendriveKey, format: u32) -> Hmac<Sha256> {
        // HMAC aceita chave de qualquer tamanho; `new_from_slice` não falha aqui.
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes())
            .unwrap_or_else(|_| unreachable!("HMAC aceita qualquer tamanho de chave"));
        mac.update(self.payload(format).as_bytes());
        mac
    }

    /// Texto JSON do arquivo, já assinado.
    ///
    /// # Errors
    ///
    /// Se algum campo tiver quebra de linha (a assinatura ficaria ambígua).
    pub fn to_json(&self, key: &PendriveKey) -> Result<String, MarkerError> {
        self.check_fields()?;
        let file = MarkerFile {
            format: MARKER_FORMAT,
            id: self.id.clone(),
            djpro_version: self.djpro_version.clone(),
            created: self.created.clone(),
            signature: hex::encode(&self.mac(key, MARKER_FORMAT).finalize().into_bytes()),
        };
        serde_json::to_string_pretty(&file)
            .map(|mut s| {
                s.push('\n');
                s
            })
            .map_err(|_| MarkerError::Unreadable)
    }

    /// Lê e **verifica** o marcador.
    ///
    /// # Errors
    ///
    /// JSON ilegível, formato desconhecido, campo inválido ou assinatura que não confere.
    pub fn from_json(text: &str, key: &PendriveKey) -> Result<Self, MarkerError> {
        let file: MarkerFile = serde_json::from_str(text).map_err(|_| MarkerError::Unreadable)?;
        if file.format != MARKER_FORMAT {
            return Err(MarkerError::UnsupportedFormat(file.format));
        }
        let marker = Self {
            id: file.id,
            djpro_version: file.djpro_version,
            created: file.created,
        };
        marker.check_fields()?;
        let signature = hex::decode(&file.signature).ok_or(MarkerError::BadSignature)?;
        marker
            .mac(key, file.format)
            .verify_slice(&signature)
            .map_err(|_| MarkerError::BadSignature)?;
        Ok(marker)
    }

    fn check_fields(&self) -> Result<(), MarkerError> {
        let plain = |s: &str| !s.is_empty() && !s.contains(['\n', '\r']);
        if Uuid::parse_str(&self.id).is_err()
            || !plain(&self.djpro_version)
            || !plain(&self.created)
        {
            return Err(MarkerError::BadField);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::KEY_LEN;

    fn key(n: u8) -> PendriveKey {
        PendriveKey::from_bytes([n; KEY_LEN])
    }

    #[test]
    fn signed_marker_round_trips() {
        let marker = Marker::new("0.1.6", "2026-12-07");
        let json = marker.to_json(&key(1)).unwrap();
        assert_eq!(Marker::from_json(&json, &key(1)).unwrap(), marker);
        assert!(json.contains("\"format\": 1"));
    }

    #[test]
    fn another_key_is_rejected() {
        let json = Marker::new("0.1.6", "2026-12-07").to_json(&key(1)).unwrap();
        assert_eq!(
            Marker::from_json(&json, &key(2)).unwrap_err(),
            MarkerError::BadSignature
        );
    }

    #[test]
    fn hand_edited_fields_are_rejected() {
        let marker = Marker::new("0.1.6", "2026-12-07");
        let json = marker.to_json(&key(1)).unwrap();
        for edited in [
            json.replace("0.1.6", "9.9.9"),
            json.replace("2026-12-07", "2020-01-01"),
            json.replace(&marker.id, &Uuid::now_v7().to_string()),
        ] {
            assert_eq!(
                Marker::from_json(&edited, &key(1)).unwrap_err(),
                MarkerError::BadSignature
            );
        }
    }

    #[test]
    fn garbage_and_unknown_formats_are_errors() {
        assert_eq!(
            Marker::from_json("não é json", &key(1)).unwrap_err(),
            MarkerError::Unreadable
        );
        let json = Marker::new("0.1.6", "2026-12-07").to_json(&key(1)).unwrap();
        assert_eq!(
            Marker::from_json(&json.replace("\"format\": 1", "\"format\": 2"), &key(1))
                .unwrap_err(),
            MarkerError::UnsupportedFormat(2)
        );
        let mut tampered: serde_json::Value = serde_json::from_str(&json).unwrap();
        tampered["signature"] = "zz".into();
        assert_eq!(
            Marker::from_json(&tampered.to_string(), &key(1)).unwrap_err(),
            MarkerError::BadSignature
        );
    }

    #[test]
    fn fields_with_line_breaks_cannot_be_signed() {
        let marker = Marker::new("0.1.6\n2", "2026-12-07");
        assert_eq!(marker.to_json(&key(1)).unwrap_err(), MarkerError::BadField);
    }
}
