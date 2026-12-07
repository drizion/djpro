//! Pendrives que este computador já preparou ou aplicou (spec §14.2.8): alimenta a lista de
//! "Pendrives que a chave de hoje reconhece" em Ajustes › Chave do pendrive.
//!
//! O registro fica em `pendrive-conhecidos.json`, na pasta de configuração do app (nunca no
//! pendrive), e guarda só rótulo, datas, quantidade de faixas e a **impressão** (não secreta) da
//! chave que assinou. Não prova nada sozinho: a assinatura só vale quando o pendrive está
//! conectado e a guarda o abre.

use std::{collections::BTreeMap, fs, path::Path};

use serde::{Deserialize, Serialize};

/// O que se sabe de um pendrive.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct KnownRecord {
    pub label: String,
    /// `AAAA-MM-DD` do preparo (o do marcador).
    pub prepared: String,
    /// Faixas na última aplicação.
    pub tracks: Option<u32>,
    /// Instante UTC (`AAAA-MM-DDTHH:MM:SSZ`) da última aplicação; registros antigos têm só `AAAA-MM-DD`.
    pub last_applied: Option<String>,
    /// Impressão da chave que assinou o marcador.
    pub key_fingerprint: String,
}

const FILE: &str = "pendrive-conhecidos.json";

pub(crate) type Registry = BTreeMap<String, KnownRecord>;

pub(crate) fn load(dir: &Path) -> Registry {
    fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Cria ou atualiza o registro de `id`. Erros só são avisados: o registro é um conforto da tela,
/// não pode impedir ninguém de preparar ou aplicar.
pub(crate) fn update(dir: &Path, id: &str, change: impl FnOnce(&mut KnownRecord)) {
    let before = load(dir);
    let mut all = before.clone();
    change(all.entry(id.to_owned()).or_default());
    if all == before {
        return;
    }
    let saved = fs::create_dir_all(dir)
        .and_then(|()| {
            serde_json::to_vec(&all)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        })
        .and_then(|json| fs::write(dir.join(FILE), json));
    if let Err(e) = saved {
        tracing::warn!(error = %e, "não foi possível guardar o registro de pendrives");
    }
}

/// Quantos pendrives o registro liga a esta impressão de chave.
pub(crate) fn count_for(dir: &Path, fingerprint: &str) -> usize {
    load(dir)
        .values()
        .filter(|r| r.key_fingerprint == fingerprint)
        .count()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn records_are_created_updated_and_counted_by_key() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path()).is_empty());

        update(dir.path(), "a", |r| {
            r.label = "DJPRO-SET".into();
            r.prepared = "2026-12-06".into();
            r.key_fingerprint = "7F3A-91C2".into();
        });
        update(dir.path(), "b", |r| r.key_fingerprint = "OUTRA".into());
        update(dir.path(), "a", |r| {
            r.tracks = Some(1020);
            r.last_applied = Some("2026-12-07".into());
        });

        let all = load(dir.path());
        assert_eq!(all["a"].label, "DJPRO-SET");
        assert_eq!(all["a"].tracks, Some(1020));
        assert_eq!(count_for(dir.path(), "7F3A-91C2"), 1);
        assert_eq!(count_for(dir.path(), "OUTRA"), 1);
        assert_eq!(count_for(dir.path(), "NENHUMA"), 0);
    }

    #[test]
    fn a_corrupt_file_reads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), b"{ quebrado").unwrap();
        assert!(load(dir.path()).is_empty());
    }
}
