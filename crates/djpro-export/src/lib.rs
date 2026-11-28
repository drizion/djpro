//! Planejamento da exportação (spec §9): dado o conjunto de faixas e a configuração do usuário
//! (blocos de pastas + tokens do nome), decide **onde** cada arquivo vai parar, sem tocar em
//! nenhum arquivo. É puro e rápido: serve à prévia ao vivo e ao executor.
//!
//! - Pastas: sequência de blocos (gênero, faixa de BPM, artista, nota, tom, ano, pasta
//!   original, texto). Faixa sem o dado cai numa pasta de reserva ("Sem gênero").
//! - Nome: sequência de tokens (BPM, gênero, artista, título, tom, nota, ano, versão,
//!   separador, texto). Tokens vazios somem junto com o separador vizinho.
//! - Limpeza: caracteres inválidos em Windows/FAT/exFAT, nomes reservados, NFC e limite de
//!   tamanho. Nomes iguais viram "Nome (2)" e são sinalizados.

use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Notação do tom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyNotation {
    /// `8A`, `11B`.
    #[default]
    Camelot,
    /// `Am`, `F#m`, `C`.
    Musical,
}

/// Como a faixa de BPM aparece no nome da pasta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BpmFormat {
    /// `120-129`.
    #[default]
    Range,
    /// `120 BPM`.
    Label,
}

fn unknown_genre() -> String {
    "Sem gênero".into()
}
fn unknown_bpm() -> String {
    "Sem BPM".into()
}
fn unknown_artist() -> String {
    "Sem artista".into()
}
fn unknown_rating() -> String {
    "Sem nota".into()
}
fn unknown_key() -> String {
    "Sem tom".into()
}
fn unknown_year() -> String {
    "Sem ano".into()
}
fn bpm_size() -> u32 {
    10
}
fn bpm_pad() -> u8 {
    3
}

/// Um nível de pasta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum FolderBlock {
    Genre {
        #[serde(default = "unknown_genre")]
        unknown: String,
    },
    Bpm {
        /// Tamanho do intervalo (5, 10, 20).
        #[serde(default = "bpm_size")]
        size: u32,
        #[serde(default)]
        format: BpmFormat,
        #[serde(default = "unknown_bpm")]
        unknown: String,
    },
    Artist {
        #[serde(default = "unknown_artist")]
        unknown: String,
    },
    Rating {
        #[serde(default = "unknown_rating")]
        unknown: String,
    },
    Key {
        #[serde(default)]
        notation: KeyNotation,
        #[serde(default = "unknown_key")]
        unknown: String,
    },
    Year {
        #[serde(default = "unknown_year")]
        unknown: String,
    },
    /// Repete a pasta em que a faixa estava na biblioteca (relativa à fonte).
    Original,
    Text {
        text: String,
    },
}

/// Uma peça do nome do arquivo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum NameToken {
    Bpm {
        /// Zeros à esquerda (`098` = 3).
        #[serde(default = "bpm_pad")]
        pad: u8,
        /// Casas decimais (0 = arredondado).
        #[serde(default)]
        decimals: u8,
    },
    Genre,
    Artist,
    Title,
    Key {
        #[serde(default)]
        notation: KeyNotation,
    },
    Rating,
    Year,
    Version,
    Sep {
        text: String,
    },
    Text {
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ExportConfig {
    #[serde(default)]
    pub folders: Vec<FolderBlock>,
    #[serde(default)]
    pub name: Vec<NameToken>,
}

/// O que o planejador precisa saber de cada faixa.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportTrack {
    pub id: i64,
    pub src: PathBuf,
    pub file_size: i64,
    /// Pasta de origem relativa à fonte, com `/` (vazia se estava na raiz).
    pub rel_dir: String,
    /// Nome do arquivo original sem extensão (reserva quando o modelo de nome fica vazio).
    pub orig_stem: String,
    /// Extensão sem ponto (`mp3`, `wav`).
    pub ext: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub rating: u8,
    pub year: Option<i32>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanItem {
    pub id: i64,
    pub src: PathBuf,
    /// Destino relativo à raiz, com `/`.
    pub dest_rel: String,
    pub size: i64,
    /// O nome colidiu com outro e ganhou um sufixo.
    pub renamed: bool,
    /// Caminho relativo acima do limite recomendado.
    pub too_long: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    pub conflicts: usize,
    pub too_long: usize,
    /// Nomes das pastas de reserva usadas ("Sem gênero"...), para destacar na prévia.
    pub fallback_folders: HashSet<String>,
}

/// Limite de cada componente do caminho (pasta ou nome de arquivo).
pub const MAX_COMPONENT: usize = 120;
/// Caminho relativo acima disto é sinalizado (CDJ/XDJ e FAT têm limites baixos).
pub const MAX_REL_PATH: usize = 200;

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Torna um texto seguro como nome de pasta ou arquivo em Windows, macOS, Linux e FAT/exFAT.
#[must_use]
pub fn clean_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.nfc() {
        match c {
            '/' | '\\' | ':' | '|' => out.push('-'),
            '*' | '?' | '"' | '<' | '>' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|c| c == '.' || c == ' ').to_owned();
    let truncated: String = trimmed.chars().take(MAX_COMPONENT).collect();
    let truncated = truncated.trim_end_matches(['.', ' ']).to_owned();
    if truncated.is_empty() {
        return "_".into();
    }
    let upper = truncated.split('.').next().unwrap_or("").to_uppercase();
    if RESERVED.contains(&upper.as_str()) {
        return format!("_{truncated}");
    }
    truncated
}

const CAMELOT: [(&str, &str); 24] = [
    ("1A", "Abm"),
    ("2A", "Ebm"),
    ("3A", "Bbm"),
    ("4A", "Fm"),
    ("5A", "Cm"),
    ("6A", "Gm"),
    ("7A", "Dm"),
    ("8A", "Am"),
    ("9A", "Em"),
    ("10A", "Bm"),
    ("11A", "F#m"),
    ("12A", "C#m"),
    ("1B", "B"),
    ("2B", "F#"),
    ("3B", "Db"),
    ("4B", "Ab"),
    ("5B", "Eb"),
    ("6B", "Bb"),
    ("7B", "F"),
    ("8B", "C"),
    ("9B", "G"),
    ("10B", "D"),
    ("11B", "A"),
    ("12B", "E"),
];

/// Converte o tom para a notação pedida. Tom desconhecido volta como está.
#[must_use]
pub fn key_in(key: &str, notation: KeyNotation) -> String {
    let k = key.trim();
    let found = CAMELOT
        .iter()
        .find(|(c, m)| c.eq_ignore_ascii_case(k) || m.eq_ignore_ascii_case(k));
    match (found, notation) {
        (Some((c, _)), KeyNotation::Camelot) => (*c).to_owned(),
        (Some((_, m)), KeyNotation::Musical) => (*m).to_owned(),
        (None, _) => k.to_owned(),
    }
}

#[allow(clippy::ref_option)]
fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

/// Valor do bloco de pasta para a faixa. `None` em `Original` sem pasta (nenhum nível).
fn folder_levels(
    block: &FolderBlock,
    t: &ExportTrack,
    fallbacks: &mut HashSet<String>,
) -> Vec<String> {
    let mut fb = |s: &str| {
        fallbacks.insert(clean_component(s));
        vec![clean_component(s)]
    };
    match block {
        FolderBlock::Genre { unknown } => match non_empty(&t.genre) {
            Some(g) => vec![clean_component(g)],
            None => fb(unknown),
        },
        FolderBlock::Artist { unknown } => match non_empty(&t.artist) {
            Some(a) => vec![clean_component(a)],
            None => fb(unknown),
        },
        FolderBlock::Bpm {
            size,
            format,
            unknown,
        } => match t.bpm {
            Some(b) if b > 0.0 => {
                let size = (*size).max(1);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let low = (b.floor() as u32 / size) * size;
                vec![match format {
                    BpmFormat::Range => format!("{low}-{}", low + size - 1),
                    BpmFormat::Label => format!("{low} BPM"),
                }]
            }
            _ => fb(unknown),
        },
        FolderBlock::Rating { unknown } => {
            if t.rating == 0 {
                fb(unknown)
            } else {
                vec![format!(
                    "{} estrela{}",
                    t.rating,
                    if t.rating == 1 { "" } else { "s" }
                )]
            }
        }
        FolderBlock::Key { notation, unknown } => match non_empty(&t.key) {
            Some(k) => vec![clean_component(&key_in(k, *notation))],
            None => fb(unknown),
        },
        FolderBlock::Year { unknown } => match t.year {
            Some(y) => vec![y.to_string()],
            None => fb(unknown),
        },
        FolderBlock::Original => t
            .rel_dir
            .split('/')
            .filter(|p| !p.is_empty())
            .map(clean_component)
            .collect(),
        FolderBlock::Text { text } => {
            if text.trim().is_empty() {
                Vec::new()
            } else {
                vec![clean_component(text)]
            }
        }
    }
}

/// Peça do nome já resolvida: texto e se é separador.
struct Piece {
    text: String,
    sep: bool,
}

fn token_piece(tok: &NameToken, t: &ExportTrack) -> Piece {
    let value = |s: String| Piece {
        text: s,
        sep: false,
    };
    match tok {
        NameToken::Bpm { pad, decimals } => value(match t.bpm {
            Some(b) if b > 0.0 => {
                let width = usize::from(*pad)
                    + if *decimals > 0 {
                        usize::from(*decimals) + 1
                    } else {
                        0
                    };
                format!("{b:0width$.prec$}", prec = usize::from(*decimals))
            }
            _ => String::new(),
        }),
        NameToken::Genre => value(non_empty(&t.genre).unwrap_or_default().to_owned()),
        NameToken::Artist => value(non_empty(&t.artist).unwrap_or_default().to_owned()),
        NameToken::Title => value(non_empty(&t.title).unwrap_or_default().to_owned()),
        NameToken::Key { notation } => value(
            non_empty(&t.key)
                .map(|k| key_in(k, *notation))
                .unwrap_or_default(),
        ),
        NameToken::Rating => value(if t.rating == 0 {
            String::new()
        } else {
            t.rating.to_string()
        }),
        NameToken::Year => value(t.year.map(|y| y.to_string()).unwrap_or_default()),
        NameToken::Version => value(non_empty(&t.version).unwrap_or_default().to_owned()),
        NameToken::Text { text } => value(text.clone()),
        NameToken::Sep { text } => Piece {
            text: text.clone(),
            sep: true,
        },
    }
}

/// Monta o nome (sem extensão). Tokens vazios somem, e os separadores que sobrariam no
/// começo, no fim ou colados uns nos outros também.
fn build_stem(tokens: &[NameToken], t: &ExportTrack) -> String {
    let pieces: Vec<Piece> = tokens.iter().map(|k| token_piece(k, t)).collect();
    let mut out = String::new();
    let mut pending_sep: Option<&str> = None;
    for p in &pieces {
        if p.sep {
            // Só o primeiro separador entre dois valores conta.
            if pending_sep.is_none() {
                pending_sep = Some(&p.text);
            }
        } else if !p.text.is_empty() {
            if !out.is_empty() {
                out.push_str(pending_sep.unwrap_or_default());
            }
            pending_sep = None;
            out.push_str(&p.text);
        }
    }
    let stem = clean_component(&out);
    if out.trim().is_empty() || stem == "_" {
        clean_component(&t.orig_stem)
    } else {
        stem
    }
}

/// Planeja a exportação de todas as faixas. Determinístico: a ordem das faixas decide quem
/// fica com o nome limpo e quem ganha o sufixo `(2)` num conflito.
#[must_use]
pub fn plan(tracks: &[ExportTrack], cfg: &ExportConfig) -> Plan {
    let mut out = Plan::default();
    let mut taken: HashSet<String> = HashSet::new();
    // Sem tokens de nome, mantém o nome original.
    let default_name = [
        NameToken::Artist,
        NameToken::Sep { text: " - ".into() },
        NameToken::Title,
    ];
    let tokens: &[NameToken] = if cfg.name.is_empty() {
        &default_name
    } else {
        &cfg.name
    };

    for t in tracks {
        let mut parts: Vec<String> = Vec::new();
        for b in &cfg.folders {
            parts.extend(folder_levels(b, t, &mut out.fallback_folders));
        }
        let stem = if cfg.name.is_empty()
            && non_empty(&t.artist).is_none()
            && non_empty(&t.title).is_none()
        {
            clean_component(&t.orig_stem)
        } else {
            build_stem(tokens, t)
        };
        let ext = t.ext.to_lowercase();
        let dir = parts.join("/");

        let mut n = 1;
        let (rel, renamed) = loop {
            let name = if n == 1 {
                format!("{stem}.{ext}")
            } else {
                format!("{stem} ({n}).{ext}")
            };
            let rel = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            if taken.insert(rel.to_lowercase()) {
                break (rel, n > 1);
            }
            n += 1;
        };
        let too_long = rel.chars().count() > MAX_REL_PATH;
        out.conflicts += usize::from(renamed);
        out.too_long += usize::from(too_long);
        out.items.push(PlanItem {
            id: t.id,
            src: t.src.clone(),
            dest_rel: rel,
            size: t.file_size,
            renamed,
            too_long,
        });
    }
    out
}

/// Nó da árvore de prévia (spec §9.3).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Node {
    pub name: String,
    /// Faixas neste nó, contando as das subpastas.
    pub count: usize,
    pub bytes: i64,
    /// Pasta de reserva ("Sem gênero"): a prévia a destaca com ⚠.
    pub warn: bool,
    pub children: Vec<Node>,
    /// Alguns nomes de arquivo de exemplo (só em pastas folha).
    pub samples: Vec<String>,
}

/// Quantos nomes de exemplo cada pasta mostra.
pub const SAMPLES_PER_FOLDER: usize = 3;

#[derive(Default)]
struct Build {
    count: usize,
    bytes: i64,
    children: BTreeMap<String, Build>,
    samples: Vec<String>,
}

fn finish(name: &str, b: Build, fallbacks: &HashSet<String>) -> Node {
    Node {
        name: name.to_owned(),
        count: b.count,
        bytes: b.bytes,
        warn: fallbacks.contains(name),
        children: b
            .children
            .into_iter()
            .map(|(n, c)| finish(&n, c, fallbacks))
            .collect(),
        samples: b.samples,
    }
}

/// Árvore de pastas do plano, com contagens, ordenada por nome.
#[must_use]
pub fn tree(plan: &Plan, root_name: &str) -> Node {
    let mut root = Build::default();
    for item in &plan.items {
        let mut parts: Vec<&str> = item.dest_rel.split('/').collect();
        let file = parts.pop().unwrap_or_default();
        let mut node = &mut root;
        node.count += 1;
        node.bytes += item.size;
        for p in parts {
            node = node.children.entry(p.to_owned()).or_default();
            node.count += 1;
            node.bytes += item.size;
        }
        if node.samples.len() < SAMPLES_PER_FOLDER {
            node.samples.push(file.to_owned());
        }
    }
    finish(root_name, root, &plan.fallback_folders)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn track(
        id: i64,
        artist: &str,
        title: &str,
        genre: Option<&str>,
        bpm: Option<f64>,
    ) -> ExportTrack {
        ExportTrack {
            id,
            src: PathBuf::from(format!("/m/{id}.wav")),
            file_size: 1000,
            rel_dir: "Pack/2019".into(),
            orig_stem: format!("orig{id}"),
            ext: "MP3".into(),
            title: Some(title.into()),
            artist: Some(artist.into()),
            genre: genre.map(Into::into),
            bpm,
            key: Some("8A".into()),
            rating: 4,
            year: Some(2018),
            version: Some("Extended Mix".into()),
        }
    }

    fn cfg(json: &str) -> ExportConfig {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn spec_example_genre_bpm_range_and_name() {
        let c = cfg(r#"{"folders":[{"kind":"genre"},{"kind":"bpm","size":10}],
                "name":[{"kind":"bpm","pad":3},{"kind":"sep","text":" - "},{"kind":"artist"},
                        {"kind":"sep","text":" - "},{"kind":"title"}]}"#);
        let p = plan(
            &[track(
                1,
                "Purple Disco Machine",
                "Hypnotized",
                Some("House"),
                Some(124.4),
            )],
            &c,
        );
        assert_eq!(
            p.items[0].dest_rel,
            "House/120-129/124 - Purple Disco Machine - Hypnotized.mp3"
        );
    }

    #[test]
    fn fallback_folders_and_missing_tokens_drop_their_separators() {
        let c = cfg(
            r#"{"folders":[{"kind":"genre"},{"kind":"bpm","format":"label"}],
                "name":[{"kind":"bpm"},{"kind":"sep","text":" - "},{"kind":"artist"},
                        {"kind":"sep","text":" - "},{"kind":"title"}]}"#,
        );
        let p = plan(&[track(1, "Fisher", "Losing It", None, None)], &c);
        assert_eq!(
            p.items[0].dest_rel,
            "Sem gênero/Sem BPM/Fisher - Losing It.mp3"
        );
        assert!(
            p.fallback_folders.contains("Sem gênero") && p.fallback_folders.contains("Sem BPM")
        );
        let t = tree(&p, "USB");
        assert!(t.children[0].warn && t.children[0].children[0].warn);
    }

    #[test]
    fn bpm_options_key_notation_rating_year_original() {
        let c = cfg(
            r#"{"folders":[{"kind":"key","notation":"musical"},{"kind":"rating"},{"kind":"year"},{"kind":"original"}],
                "name":[{"kind":"bpm","pad":3,"decimals":1},{"kind":"sep","text":"_"},{"kind":"key"},
                        {"kind":"sep","text":"_"},{"kind":"text","text":"v"},{"kind":"version"}]}"#,
        );
        let p = plan(&[track(1, "A", "B", Some("X"), Some(98.0))], &c);
        assert_eq!(
            p.items[0].dest_rel,
            "Am/4 estrelas/2018/Pack/2019/098.0_8A_vExtended Mix.mp3"
        );
    }

    #[test]
    fn sanitizes_invalid_and_reserved_names_and_normalizes_unicode() {
        assert_eq!(clean_component("AC/DC: Back?"), "AC-DC- Back");
        assert_eq!(clean_component("  nome.  "), "nome");
        assert_eq!(clean_component("CON"), "_CON");
        assert_eq!(clean_component("nul.txt"), "_nul.txt");
        assert_eq!(clean_component("???"), "_");
        // NFD (e + acento combinado) vira NFC.
        assert_eq!(clean_component("cafe\u{301}"), "caf\u{e9}");
        assert_eq!(
            clean_component(&"x".repeat(300)).chars().count(),
            MAX_COMPONENT
        );
    }

    #[test]
    fn name_conflicts_get_a_suffix_case_insensitively_and_are_flagged() {
        let c = cfg(
            r#"{"folders":[],"name":[{"kind":"artist"},{"kind":"sep","text":" - "},{"kind":"title"}]}"#,
        );
        let tracks = [
            track(1, "Fisher", "Losing It", None, None),
            track(2, "FISHER", "losing it", None, None),
            track(3, "Fisher", "Losing It", None, None),
        ];
        let p = plan(&tracks, &c);
        let names: Vec<_> = p.items.iter().map(|i| i.dest_rel.as_str()).collect();
        assert_eq!(
            names,
            [
                "Fisher - Losing It.mp3",
                "FISHER - losing it (2).mp3",
                "Fisher - Losing It (3).mp3"
            ]
        );
        assert_eq!(p.conflicts, 2);
    }

    #[test]
    fn empty_name_template_or_values_fall_back_to_the_original_name() {
        let mut t = track(1, "", "", None, None);
        t.artist = None;
        t.title = None;
        let p = plan(&[t], &ExportConfig::default());
        assert_eq!(p.items[0].dest_rel, "orig1.mp3");
    }

    #[test]
    fn long_paths_are_flagged() {
        let c = cfg(
            r#"{"folders":[{"kind":"text","text":"a"},{"kind":"artist"}],"name":[{"kind":"title"}]}"#,
        );
        let mut t = track(1, &"A".repeat(120), &"T".repeat(120), None, None);
        t.title = Some("T".repeat(120));
        let p = plan(&[t], &c);
        assert_eq!(p.too_long, 1);
        assert!(p.items[0].too_long);
    }

    #[test]
    fn key_conversion_both_ways() {
        assert_eq!(key_in("8A", KeyNotation::Musical), "Am");
        assert_eq!(key_in("Am", KeyNotation::Camelot), "8A");
        assert_eq!(key_in("12b", KeyNotation::Musical), "E");
        assert_eq!(key_in("???", KeyNotation::Camelot), "???");
    }

    #[test]
    fn tree_counts_and_samples() {
        let c = cfg(r#"{"folders":[{"kind":"genre"}],"name":[{"kind":"title"}]}"#);
        let tracks: Vec<_> = (1..=5)
            .map(|i| {
                track(
                    i,
                    "A",
                    &format!("T{i}"),
                    Some(if i <= 3 { "House" } else { "Techno" }),
                    None,
                )
            })
            .collect();
        let t = tree(&plan(&tracks, &c), "USB");
        assert_eq!((t.count, t.bytes), (5, 5000));
        assert_eq!(t.children.len(), 2);
        let house = &t.children[0];
        assert_eq!(
            (house.name.as_str(), house.count, house.samples.len()),
            ("House", 3, 3)
        );
        assert_eq!(t.children[1].count, 2);
    }

    #[test]
    fn config_defaults_deserialize_from_minimal_json() {
        let c = cfg(r#"{"folders":[{"kind":"bpm"},{"kind":"genre"}]}"#);
        assert_eq!(
            c.folders[0],
            FolderBlock::Bpm {
                size: 10,
                format: BpmFormat::Range,
                unknown: "Sem BPM".into()
            }
        );
        assert_eq!(c.name, vec![]);
    }
}
