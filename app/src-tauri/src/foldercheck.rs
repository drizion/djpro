//! "Verificar pasta antes de importar" (spec §7.5): compara os arquivos de uma pasta com a
//! biblioteca **sem importar nada**. Hoje reconhece o arquivo idêntico (hash rápido + tamanho)
//! e a mesma música pelo nome do arquivo (artista e título), comparando a qualidade. A
//! comparação por fingerprint entra quando a assinatura do conteúdo estiver disponível aqui.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::{collections::HashMap, path::Path};

use djpro_core::model::AudioFormat;
use djpro_db::duplicates::{IndexRow, library_index, song_key};
use djpro_modules::builtin::pattern::{Token, detect, stem};
use serde::Serialize;
use tauri::State;
use walkdir::WalkDir;

use crate::{error::IpcResult, state::AppState};

/// Situação de um arquivo da pasta em relação à biblioteca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Verdict {
    /// Idêntico a uma faixa que você já tem.
    Known,
    /// A mesma música, em qualidade melhor que a sua.
    Better,
    /// A mesma música, em qualidade igual ou pior.
    SameOrWorse,
    /// Não está na biblioteca.
    New,
}

fn quality(format: &str, bitrate: Option<u32>) -> u32 {
    match format {
        "wav" | "aiff" | "flac" => 1_000_000,
        _ => bitrate.unwrap_or(128),
    }
}

/// Classifica um arquivo. `hash`/`size` identificam o conteúdo; `name` é o nome sem extensão.
fn classify(
    index: &Index,
    hash: Option<&str>,
    size: i64,
    name: &str,
    format: &str,
    bitrate: Option<u32>,
) -> Verdict {
    if let Some(h) = hash
        && index.by_hash.contains(&(h.to_owned(), size))
    {
        return Verdict::Known;
    }
    let key = detect(name).and_then(|(_, caps)| {
        let get = |t: Token| caps.iter().find(|(k, _)| *k == t).map(|(_, v)| v.as_str());
        song_key(get(Token::Artist)?, get(Token::Title)?)
    });
    let Some(best) = key.and_then(|k| index.by_song.get(&k)) else {
        return Verdict::New;
    };
    if quality(format, bitrate) > *best {
        Verdict::Better
    } else {
        Verdict::SameOrWorse
    }
}

/// Biblioteca indexada para a comparação.
struct Index {
    by_hash: std::collections::HashSet<(String, i64)>,
    /// Melhor qualidade que você tem de cada música (artista, título).
    by_song: HashMap<(String, String), u32>,
}

fn build_index(rows: &[IndexRow]) -> Index {
    let mut by_hash = std::collections::HashSet::new();
    let mut by_song: HashMap<(String, String), u32> = HashMap::new();
    for r in rows {
        if let Some(h) = &r.quick_hash {
            by_hash.insert((h.clone(), r.file_size));
        }
        if let Some(k) = r
            .artist
            .as_deref()
            .zip(r.title.as_deref())
            .and_then(|(a, t)| song_key(a, t))
        {
            let q = quality(&r.format, r.bitrate);
            by_song
                .entry(k)
                .and_modify(|b| *b = (*b).max(q))
                .or_insert(q);
        }
    }
    Index { by_hash, by_song }
}

#[derive(Debug, Serialize)]
pub(crate) struct FolderCheck {
    total: usize,
    known: usize,
    better: usize,
    same_or_worse: usize,
    new: usize,
    bytes_new: u64,
    /// Alguns arquivos de cada tipo, para conferir.
    samples: Vec<Sample>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Sample {
    name: String,
    verdict: Verdict,
}

/// Quantos exemplos por tipo a resposta traz.
const SAMPLES_PER_KIND: usize = 5;

/// Compara a pasta (recursivamente) com a biblioteca. Não altera nada.
#[tauri::command]
pub(crate) fn folder_check(state: State<'_, AppState>, path: String) -> IpcResult<FolderCheck> {
    let index = build_index(&state.with_db(|c| library_index(c))?);
    let mut out = FolderCheck {
        total: 0,
        known: 0,
        better: 0,
        same_or_worse: 0,
        new: 0,
        bytes_new: 0,
        samples: Vec::new(),
    };
    let mut per_kind: HashMap<String, usize> = HashMap::new();
    for e in WalkDir::new(Path::new(&path))
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        let Some(format) = e
            .path()
            .extension()
            .and_then(|x| x.to_str())
            .and_then(AudioFormat::from_extension)
            .filter(|_| e.file_type().is_file())
        else {
            continue;
        };
        let Ok(meta) = e.metadata() else { continue };
        let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
        let hash = djpro_scan::quick_hash(e.path()).ok();
        let bitrate = djpro_tags::read(e.path())
            .ok()
            .and_then(|i| i.props.bitrate);
        let file_name = e.file_name().to_string_lossy().into_owned();
        let verdict = classify(
            &index,
            hash.as_deref(),
            size,
            stem(&file_name),
            format.extension(),
            bitrate,
        );
        out.total += 1;
        match verdict {
            Verdict::Known => out.known += 1,
            Verdict::Better => out.better += 1,
            Verdict::SameOrWorse => out.same_or_worse += 1,
            Verdict::New => {
                out.new += 1;
                out.bytes_new += meta.len();
            }
        }
        let seen = per_kind.entry(format!("{verdict:?}")).or_default();
        if *seen < SAMPLES_PER_KIND {
            *seen += 1;
            out.samples.push(Sample {
                name: file_name,
                verdict,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(h: &str, artist: &str, title: &str, fmt: &str, br: Option<u32>) -> IndexRow {
        IndexRow {
            quick_hash: Some(h.into()),
            file_size: 100,
            artist: Some(artist.into()),
            title: Some(title.into()),
            format: fmt.into(),
            bitrate: br,
        }
    }

    #[test]
    fn classifies_known_better_worse_and_new() {
        let idx = build_index(&[row("h1", "Fisher", "Losing It", "mp3", Some(192))]);
        // Mesmo conteúdo.
        assert_eq!(
            classify(&idx, Some("h1"), 100, "qualquer", "mp3", Some(192)),
            Verdict::Known
        );
        // Mesma música em MP3 320 e em WAV: melhores que o MP3 192.
        assert_eq!(
            classify(&idx, Some("x"), 5, "Fisher - Losing It", "mp3", Some(320)),
            Verdict::Better
        );
        assert_eq!(
            classify(&idx, None, 5, "FISHER - losing it!", "wav", None),
            Verdict::Better
        );
        // Mesma música em 128: pior.
        assert_eq!(
            classify(&idx, None, 5, "Fisher - Losing It", "mp3", Some(128)),
            Verdict::SameOrWorse
        );
        // Outra música, ou nome sem padrão: nova.
        assert_eq!(
            classify(&idx, None, 5, "Mochakk - Jealous", "mp3", Some(320)),
            Verdict::New
        );
        assert_eq!(
            classify(&idx, None, 5, "faixa_01", "mp3", Some(320)),
            Verdict::New
        );
        // Mesmo tamanho mas conteúdo diferente não é "conhecido".
        assert_eq!(
            classify(&idx, Some("outro"), 100, "x - y", "mp3", None),
            Verdict::New
        );
    }
}
