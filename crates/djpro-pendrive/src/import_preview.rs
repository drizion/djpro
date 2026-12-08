//! Prévia da importação de uma Device Library (spec §14.2.9): para cada faixa do pendrive,
//! diz se ela **já está** na biblioteca do DJPro ou é **nova**. Não grava nada.
//!
//! A faixa do pendrive é uma *cópia* do áudio (o caminho dela é `/Contents/...`, que não existe
//! na biblioteca), então o casamento é por conteúdo: nome e tamanho, confirmados pelo hash
//! rápido do DJPro quando a biblioteca o tem (mesma regra de "Reconectar pastas", spec §5.3).

/// Uma faixa da biblioteca do DJPro, com o que o casamento precisa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: i64,
    /// Nome do arquivo, em minúsculas.
    pub file_name: String,
    pub file_size: i64,
    pub quick_hash: Option<String>,
}

/// Como a faixa foi reconhecida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchBy {
    /// Hash rápido igual (mesmo conteúdo, mesmo com outro nome).
    QuickHash,
    /// Mesmo nome e mesmo tamanho (a biblioteca ainda não tem o hash rápido).
    NameSize,
}

/// O que a prévia concluiu de uma faixa do pendrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// Já está na biblioteca (`id` da faixa).
    Existing { id: i64, by: MatchBy },
    /// Não está na biblioteca.
    New,
    /// O áudio não está no pendrive: só os metadados existem, não dá para importar.
    NoAudio,
}

/// Nome do arquivo de um caminho do pendrive (`/Contents/A/b.mp3` → `b.mp3`), em minúsculas.
#[must_use]
pub fn file_name_of(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

/// Casa uma faixa do pendrive com a biblioteca.
///
/// `size` é o tamanho do áudio no pendrive (`None` se o arquivo não existe) e `quick_hash`
/// calcula o hash rápido dele; só é chamado se algum candidato tiver o mesmo tamanho.
pub fn classify(
    pendrive_path: &str,
    size: Option<u64>,
    quick_hash: impl FnOnce() -> Option<String>,
    candidates: &[Candidate],
) -> Match {
    let Some(size) = size else {
        return Match::NoAudio;
    };
    let same_size: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| u64::try_from(c.file_size).ok() == Some(size))
        .collect();
    if same_size.is_empty() {
        return Match::New;
    }
    let hash = quick_hash();
    if let Some(h) = &hash
        && let Some(c) = same_size
            .iter()
            .find(|c| c.quick_hash.as_deref() == Some(h.as_str()))
    {
        return Match::Existing {
            id: c.id,
            by: MatchBy::QuickHash,
        };
    }
    let name = file_name_of(pendrive_path);
    // Sem hash de um dos lados não dá para provar que é outro arquivo: vale nome + tamanho.
    // Com os dois hashes diferentes, é outro arquivo (mesmo nome e tamanho por coincidência).
    same_size
        .iter()
        .find(|c| c.file_name == name && (c.quick_hash.is_none() || hash.is_none()))
        .map_or(Match::New, |c| Match::Existing {
            id: c.id,
            by: MatchBy::NameSize,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: i64, name: &str, size: i64, hash: Option<&str>) -> Candidate {
        Candidate {
            id,
            file_name: name.into(),
            file_size: size,
            quick_hash: hash.map(Into::into),
        }
    }

    #[test]
    fn file_name_ignores_folders_and_case() {
        assert_eq!(file_name_of("/Contents/Artista/Faixa.MP3"), "faixa.mp3");
        assert_eq!(file_name_of("a\\b.flac"), "b.flac");
    }

    #[test]
    fn matches_by_hash_even_with_another_name() {
        let c = [cand(7, "outro.mp3", 100, Some("h1"))];
        let m = classify("/Contents/x/novo.mp3", Some(100), || Some("h1".into()), &c);
        assert_eq!(
            m,
            Match::Existing {
                id: 7,
                by: MatchBy::QuickHash
            }
        );
    }

    #[test]
    fn matches_by_name_and_size_when_library_has_no_hash() {
        let c = [cand(3, "a.mp3", 100, None)];
        let m = classify("/Contents/x/A.mp3", Some(100), || Some("h".into()), &c);
        assert_eq!(
            m,
            Match::Existing {
                id: 3,
                by: MatchBy::NameSize
            }
        );
    }

    #[test]
    fn same_name_and_size_with_different_hashes_is_new() {
        let c = [cand(3, "a.mp3", 100, Some("h1"))];
        let m = classify("/Contents/a.mp3", Some(100), || Some("h2".into()), &c);
        assert_eq!(m, Match::New);
    }

    #[test]
    fn different_size_is_new_without_hashing() {
        let c = [cand(3, "a.mp3", 100, Some("h1"))];
        let m = classify(
            "/Contents/a.mp3",
            Some(99),
            || panic!("não deveria calcular"),
            &c,
        );
        assert_eq!(m, Match::New);
    }

    #[test]
    fn missing_audio_is_reported() {
        assert_eq!(
            classify("/Contents/a.mp3", None, || None, &[]),
            Match::NoAudio
        );
    }
}
