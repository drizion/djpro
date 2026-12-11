//! Perfil por aparelho na prévia do pendrive (spec §14.2.8): quais faixas e qual sistema de
//! arquivos não servem aos aparelhos que o DJ quer atender. **Só informa**: nunca bloqueia nem
//! tira faixa do pendrive. A tabela fica em `djpro-pendrive` (`profiles/aparelhos.toml`).

use djpro_pendrive::device_profile::{self, Fs, Problem, Profile, Source};
use djpro_pendrive_guard::filesystem::FileSystem;
use serde::Serialize;

/// Quantas faixas de exemplo cada aparelho mostra na prévia (o resto vira "+ N").
const SAMPLE: usize = 12;

/// O que a prévia precisa saber de cada faixa que vai para o pendrive.
#[derive(Debug, Clone)]
pub(crate) struct TrackSpec {
    pub rel_path: String,
    pub format: String,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct CompatTrack {
    path: String,
    /// Motivos (`format`, `rate`, `depth`).
    why: Vec<&'static str>,
}

/// Resultado para um aparelho escolhido.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CompatReport {
    id: String,
    name: String,
    /// `testado`, `terceiros` ou `estimado`.
    source: &'static str,
    /// O sistema de arquivos do pendrive serve a este aparelho? `true` se não dá para saber.
    filesystem_ok: bool,
    /// Faixas que não tocam.
    unplayable: usize,
    by_format: usize,
    by_rate: usize,
    by_depth: usize,
    sample: Vec<CompatTrack>,
}

const fn source_code(s: Source) -> &'static str {
    match s {
        Source::Testado => "testado",
        Source::Terceiros => "terceiros",
        Source::Estimado => "estimado",
    }
}

/// FAT32 e exFAT são os únicos que a guarda aceita; outro nome não tem perfil.
pub(crate) fn fs_of(fs: &FileSystem) -> Option<Fs> {
    match fs {
        FileSystem::Fat32 => Some(Fs::Fat32),
        FileSystem::ExFat => Some(Fs::Exfat),
        FileSystem::Other(_) => None,
    }
}

fn report(profile: &Profile, specs: &[TrackSpec], fs: Option<Fs>) -> CompatReport {
    let (mut by_format, mut by_rate, mut by_depth, mut total) = (0, 0, 0, 0);
    let mut sample = Vec::new();
    for t in specs {
        let problems = profile.check(&t.format, t.sample_rate, t.bit_depth);
        if problems.is_empty() {
            continue;
        }
        total += 1;
        by_format += usize::from(problems.contains(&Problem::Format));
        by_rate += usize::from(problems.contains(&Problem::SampleRate));
        by_depth += usize::from(problems.contains(&Problem::BitDepth));
        if sample.len() < SAMPLE {
            sample.push(CompatTrack {
                path: t.rel_path.clone(),
                why: problems.iter().map(|p| p.code()).collect(),
            });
        }
    }
    CompatReport {
        id: profile.id.clone(),
        name: profile.name.clone(),
        source: source_code(profile.source),
        filesystem_ok: fs.is_none_or(|f| profile.accepts(f)),
        unplayable: total,
        by_format,
        by_rate,
        by_depth,
        sample,
    }
}

/// Confere as faixas contra **todos** os aparelhos da tabela, na ordem dela. A tela filtra pelos
/// que o DJ escolheu, então trocar a escolha não exige refazer a prévia.
pub(crate) fn evaluate(specs: &[TrackSpec], fs: Option<Fs>) -> Vec<CompatReport> {
    device_profile::profiles()
        .iter()
        .map(|p| report(p, specs, fs))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn spec(path: &str, format: &str, rate: u32, depth: Option<u8>) -> TrackSpec {
        TrackSpec {
            rel_path: path.into(),
            format: format.into(),
            sample_rate: Some(rate),
            bit_depth: depth,
        }
    }

    fn paths(r: &CompatReport) -> Vec<&str> {
        r.sample.iter().map(|t| t.path.as_str()).collect()
    }

    #[test]
    fn lists_exactly_the_tracks_each_model_cannot_play() {
        let specs = [
            spec("a.mp3", "mp3", 44_100, None),
            spec("b.flac", "flac", 44_100, Some(16)),
            spec("c.flac", "flac", 96_000, Some(24)),
            spec("d.wav", "wav", 96_000, Some(24)),
            spec("e.wav", "wav", 48_000, Some(32)),
            spec("f.ogg", "ogg", 44_100, None),
        ];
        let all = evaluate(&specs, Some(Fs::Exfat));
        let get = |id: &str| all.iter().find(|r| r.id == id).unwrap();
        let out = [get("cdj-2000"), get("cdj-2000nxs2"), get("cdj-3000x")];
        assert_eq!(
            paths(out[0]),
            ["b.flac", "c.flac", "d.wav", "e.wav", "f.ogg"]
        );
        assert_eq!(paths(out[1]), ["e.wav", "f.ogg"]);
        assert_eq!(paths(out[2]), ["e.wav", "f.ogg"]);
        assert_eq!(
            (out[0].by_format, out[0].by_rate, out[0].by_depth),
            (3, 1, 1)
        );
        // exFAT: só o 3000X aceita.
        assert!(!out[0].filesystem_ok && !out[1].filesystem_ok && out[2].filesystem_ok);
    }

    #[test]
    fn unknown_fs_is_not_flagged() {
        let out = evaluate(&[], None);
        assert_eq!(out.len(), device_profile::profiles().len());
        assert!(out.iter().all(|r| r.filesystem_ok && r.unplayable == 0));
    }

    #[test]
    fn sample_is_capped_but_counts_are_not() {
        let specs: Vec<_> = (0..40)
            .map(|i| spec(&format!("{i}.ogg"), "ogg", 44_100, None))
            .collect();
        let out = evaluate(&specs, None);
        assert_eq!(out[0].unplayable, 40);
        assert_eq!(out[0].sample.len(), SAMPLE);
    }
}
