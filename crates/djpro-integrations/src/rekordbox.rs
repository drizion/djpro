//! Rekordbox via `rekordbox.xml` (spec §14.2): gera a coleção e as playlists para importar em
//! Rekordbox › Preferências › Avançado › Banco de dados › "rekordbox xml".
//!
//! O formato é o `DJ_PLAYLISTS` do Pioneer: `COLLECTION` com um `TRACK` por faixa (e um
//! `TEMPO` quando há beatgrid) e `PLAYLISTS` com pastas (`Type="0"`) e listas (`Type="1"`).

use std::{collections::BTreeMap, fmt::Write as _, path::Path};

/// Hot cue, cue de memória ou loop (`POSITION_MARK`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CuePoint {
    /// Slot do hot cue, 0 (A) a 7 (H); `None` = cue de memória.
    pub slot: Option<u8>,
    pub start_ms: i64,
    /// Fim do loop (`Type="4"`); `None` = cue simples.
    pub end_ms: Option<i64>,
    pub name: Option<String>,
    /// Cor `#RRGGBB`, usada só nos hot cues.
    pub color: Option<String>,
}

/// Uma faixa da coleção.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub id: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub comments: Option<String>,
    /// Versão/remix ("Extended Mix").
    pub mix: Option<String>,
    pub tonality: Option<String>,
    /// `wav`, `mp3`, `aiff`, `flac`, `m4a`…
    pub format: String,
    pub size: i64,
    pub duration_ms: Option<i64>,
    pub year: Option<i32>,
    pub bpm: Option<f64>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    /// Estrelas, 0–5.
    pub rating: u8,
    /// Data de inclusão, `AAAA-MM-DD`.
    pub date_added: Option<String>,
    /// Primeiro tempo do beatgrid em ms, se houver.
    pub first_beat_ms: Option<f64>,
    /// Arquivo para onde o Rekordbox vai apontar.
    pub path: std::path::PathBuf,
    /// Hot cues e cues de memória, com a posição no arquivo.
    pub cues: Vec<CuePoint>,
}

/// Árvore de playlists.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Folder { name: String, children: Vec<Node> },
    Playlist { name: String, tracks: Vec<i64> },
}

/// Escapa texto para atributo XML.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Caracteres de controle são inválidos em XML 1.0.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// `file://localhost/` + caminho com `/` e bytes não seguros em `%XX` (UTF-8).
#[must_use]
pub fn location_url(path: &Path) -> String {
    let p = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://localhost");
    if !p.starts_with('/') {
        out.push('/');
    }
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/' | b':') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn kind(format: &str) -> String {
    match format.to_lowercase().as_str() {
        "mp3" => "MP3 File".into(),
        "wav" => "WAV File".into(),
        "aiff" | "aif" => "AIFF File".into(),
        "flac" => "FLAC File".into(),
        "m4a" => "M4A File".into(),
        other => format!("{} File", other.to_uppercase()),
    }
}

fn attr(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, " {name}=\"{}\"", esc(value));
}

fn opt(out: &mut String, name: &str, value: Option<&str>) {
    if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
        attr(out, name, v);
    }
}

fn parse_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some((v(0)?, v(2)?, v(4)?))
}

#[allow(clippy::cast_precision_loss)]
fn write_track(out: &mut String, t: &Track) {
    out.push_str("    <TRACK");
    attr(out, "TrackID", &t.id.to_string());
    attr(out, "Name", t.title.as_deref().unwrap_or_default());
    attr(out, "Artist", t.artist.as_deref().unwrap_or_default());
    opt(out, "Album", t.album.as_deref());
    opt(out, "Genre", t.genre.as_deref());
    attr(out, "Kind", &kind(&t.format));
    attr(out, "Size", &t.size.to_string());
    if let Some(ms) = t.duration_ms {
        attr(out, "TotalTime", &((ms + 500) / 1000).to_string());
    }
    if let Some(y) = t.year {
        attr(out, "Year", &y.to_string());
    }
    if let Some(b) = t.bpm {
        attr(out, "AverageBpm", &format!("{b:.2}"));
    }
    opt(out, "DateAdded", t.date_added.as_deref());
    if let Some(b) = t.bitrate {
        attr(out, "BitRate", &b.to_string());
    }
    if let Some(r) = t.sample_rate {
        attr(out, "SampleRate", &r.to_string());
    }
    opt(out, "Comments", t.comments.as_deref());
    // A escala do Rekordbox é 0, 51, 102, 153, 204, 255.
    attr(
        out,
        "Rating",
        &(u32::from(t.rating.min(5)) * 51).to_string(),
    );
    attr(out, "Location", &location_url(&t.path));
    opt(out, "Tonality", t.tonality.as_deref());
    opt(out, "Mix", t.mix.as_deref());
    let tempo = match (t.first_beat_ms, t.bpm) {
        // Tempo 1 antes do início do arquivo (ataque cortado): vale o próximo compasso.
        (Some(first), Some(bpm)) if bpm > 0.0 => {
            let bar_ms = 4.0 * 60_000.0 / bpm;
            Some((if first < 0.0 { first + bar_ms } else { first }, bpm))
        }
        _ => None,
    };
    if tempo.is_none() && t.cues.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    if let Some((first, bpm)) = tempo {
        out.push_str("      <TEMPO");
        attr(out, "Inizio", &format!("{:.3}", (first / 1000.0).max(0.0)));
        attr(out, "Bpm", &format!("{bpm:.2}"));
        attr(out, "Metro", "4/4");
        attr(out, "Battito", "1");
        out.push_str("/>\n");
    }
    for c in &t.cues {
        out.push_str("      <POSITION_MARK");
        attr(out, "Name", c.name.as_deref().unwrap_or_default());
        // Type 0 = cue, Type 4 = loop (com `End`).
        let end = c.end_ms.filter(|e| *e > c.start_ms);
        attr(out, "Type", if end.is_some() { "4" } else { "0" });
        attr(
            out,
            "Start",
            &format!("{:.3}", (c.start_ms as f64 / 1000.0).max(0.0)),
        );
        if let Some(e) = end {
            attr(out, "End", &format!("{:.3}", e as f64 / 1000.0));
        }
        // Hot cues levam o número do slot (0–7) e a cor; memória usa -1.
        attr(out, "Num", &c.slot.map_or(-1, i32::from).to_string());
        if c.slot.is_some()
            && let Some((r, g, b)) = c.color.as_deref().and_then(parse_rgb)
        {
            attr(out, "Red", &r.to_string());
            attr(out, "Green", &g.to_string());
            attr(out, "Blue", &b.to_string());
        }
        out.push_str("/>\n");
    }
    out.push_str("    </TRACK>\n");
}

fn write_node(out: &mut String, n: &Node, depth: usize) {
    let pad = "  ".repeat(depth);
    match n {
        Node::Folder { name, children } => {
            let _ = writeln!(
                out,
                "{pad}<NODE Name=\"{}\" Type=\"0\" Count=\"{}\">",
                esc(name),
                children.len()
            );
            for c in children {
                write_node(out, c, depth + 1);
            }
            let _ = writeln!(out, "{pad}</NODE>");
        }
        Node::Playlist { name, tracks } => {
            let _ = writeln!(
                out,
                "{pad}<NODE Name=\"{}\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">",
                esc(name),
                tracks.len()
            );
            for id in tracks {
                let _ = writeln!(out, "{pad}  <TRACK Key=\"{id}\"/>");
            }
            let _ = writeln!(out, "{pad}</NODE>");
        }
    }
}

/// Gera o `rekordbox.xml`. As playlists ficam numa pasta `root_name` dentro de `ROOT`.
#[must_use]
pub fn write_xml(tracks: &[Track], playlists: &[Node], root_name: &str) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DJ_PLAYLISTS Version=\"1.0.0\">\n");
    out.push_str("  <PRODUCT Name=\"rekordbox\" Version=\"6.0.0\" Company=\"Pioneer DJ\"/>\n");
    let _ = writeln!(out, "  <COLLECTION Entries=\"{}\">", tracks.len());
    for t in tracks {
        write_track(&mut out, t);
    }
    out.push_str("  </COLLECTION>\n  <PLAYLISTS>\n");
    let root = Node::Folder {
        name: root_name.to_owned(),
        children: playlists.to_vec(),
    };
    out.push_str("    <NODE Type=\"0\" Name=\"ROOT\" Count=\"1\">\n");
    write_node(&mut out, &root, 3);
    out.push_str("    </NODE>\n  </PLAYLISTS>\n</DJ_PLAYLISTS>\n");
    out
}

#[derive(Default)]
struct Dir {
    files: Vec<i64>,
    dirs: BTreeMap<String, Dir>,
}

fn dir_to_nodes(d: Dir, loose_name: &str) -> Vec<Node> {
    let mut out = Vec::new();
    let has_dirs = !d.dirs.is_empty();
    if !d.files.is_empty() {
        out.push(Node::Playlist {
            name: if has_dirs {
                loose_name.to_owned()
            } else {
                String::new()
            },
            tracks: d.files,
        });
    }
    for (name, child) in d.dirs {
        let only_files = child.dirs.is_empty();
        let mut nodes = dir_to_nodes(child, loose_name);
        if only_files {
            if let Some(Node::Playlist { tracks, .. }) = nodes.pop() {
                out.push(Node::Playlist { name, tracks });
            }
        } else {
            out.push(Node::Folder {
                name,
                children: nodes,
            });
        }
    }
    out
}

/// Monta as playlists espelhando a estrutura de pastas: cada pasta que só tem arquivos vira uma
/// playlist; pasta com subpastas vira pasta de playlists (arquivos soltos nela vão para uma
/// playlist chamada `loose_name`). `entries` são `(id da faixa, caminho relativo com /)`.
#[must_use]
pub fn playlists_from_paths(entries: &[(i64, &str)], loose_name: &str) -> Vec<Node> {
    let mut root = Dir::default();
    for (id, path) in entries {
        let mut parts: Vec<&str> = path.split('/').collect();
        parts.pop();
        let mut d = &mut root;
        for p in parts {
            d = d.dirs.entry(p.to_owned()).or_default();
        }
        d.files.push(*id);
    }
    let mut nodes = dir_to_nodes(root, loose_name);
    // Arquivos na raiz (sem pasta) ficam numa playlist com o nome de reserva.
    for n in &mut nodes {
        if let Node::Playlist { name, .. } = n
            && name.is_empty()
        {
            loose_name.clone_into(name);
        }
    }
    nodes
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use quick_xml::{Reader, events::Event};

    use super::*;

    fn track(id: i64) -> Track {
        Track {
            id,
            title: Some("Losing It & Co <3>".into()),
            artist: Some("Fisher".into()),
            genre: Some("Tech House".into()),
            format: "wav".into(),
            size: 1234,
            duration_ms: Some(131_600),
            bpm: Some(125.5),
            rating: 4,
            tonality: Some("8A".into()),
            path: std::path::PathBuf::from("C:\\Músicas\\a b\\Losing It.wav"),
            ..Default::default()
        }
    }

    /// Percorre o XML inteiro: falha se não for bem formado.
    fn well_formed(xml: &str) -> Vec<(String, Vec<(String, String)>)> {
        let mut r = Reader::from_str(xml);
        let mut elements = Vec::new();
        loop {
            match r.read_event().unwrap() {
                Event::Start(e) | Event::Empty(e) => {
                    let name = String::from_utf8_lossy(e.name().as_ref().as_bytes()).into_owned();
                    let attrs = e
                        .attributes()
                        .map(|a| {
                            let a = a.unwrap();
                            (
                                String::from_utf8_lossy(a.key.as_ref().as_bytes()).into_owned(),
                                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .unwrap()
                                    .into_owned(),
                            )
                        })
                        .collect();
                    elements.push((name, attrs));
                }
                Event::Eof => break,
                _ => {}
            }
        }
        elements
    }

    fn get<'a>(attrs: &'a [(String, String)], k: &str) -> Option<&'a str> {
        attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn collection_has_escaped_fields_scaled_rating_and_url() {
        let mut t = track(1);
        t.first_beat_ms = Some(25.0);
        let xml = write_xml(&[t], &[], "DJPro");
        let els = well_formed(&xml);
        let (_, a) = els.iter().find(|(n, _)| n == "TRACK").unwrap();
        assert_eq!(get(a, "Name"), Some("Losing It & Co <3>"));
        assert_eq!(get(a, "Rating"), Some("204"));
        assert_eq!(get(a, "AverageBpm"), Some("125.50"));
        assert_eq!(get(a, "TotalTime"), Some("132"));
        assert_eq!(get(a, "Kind"), Some("WAV File"));
        assert_eq!(get(a, "Tonality"), Some("8A"));
        assert_eq!(
            get(a, "Location"),
            Some("file://localhost/C:/M%C3%BAsicas/a%20b/Losing%20It.wav")
        );
        let (_, tempo) = els.iter().find(|(n, _)| n == "TEMPO").unwrap();
        assert_eq!(
            (get(tempo, "Inizio"), get(tempo, "Bpm")),
            (Some("0.025"), Some("125.50"))
        );
        let (_, coll) = els.iter().find(|(n, _)| n == "COLLECTION").unwrap();
        assert_eq!(get(coll, "Entries"), Some("1"));
    }

    #[test]
    fn cues_become_position_marks_with_slot_and_color() {
        let mut t = track(1);
        t.cues = vec![
            CuePoint {
                slot: Some(0),
                start_ms: 12_345,
                name: Some("Intro".into()),
                color: Some("#FF4D5E".into()),
                ..CuePoint::default()
            },
            CuePoint {
                slot: None,
                start_ms: 60_000,
                ..CuePoint::default()
            },
            CuePoint {
                slot: Some(1),
                start_ms: 90_000,
                end_ms: Some(93_750),
                color: Some("#2E7CF6".into()),
                ..CuePoint::default()
            },
        ];
        let xml = write_xml(&[t], &[], "DJPro");
        let els = well_formed(&xml);
        let marks: Vec<_> = els.iter().filter(|(n, _)| n == "POSITION_MARK").collect();
        assert_eq!(marks.len(), 3);
        assert_eq!(get(&marks[0].1, "Type"), Some("0"));
        assert_eq!(get(&marks[0].1, "End"), None);
        assert_eq!(
            (
                get(&marks[2].1, "Type"),
                get(&marks[2].1, "End"),
                get(&marks[2].1, "Num")
            ),
            (Some("4"), Some("93.750"), Some("1"))
        );
        assert_eq!(get(&marks[0].1, "Start"), Some("12.345"));
        assert_eq!(get(&marks[0].1, "Num"), Some("0"));
        assert_eq!(get(&marks[0].1, "Name"), Some("Intro"));
        assert_eq!(
            (get(&marks[0].1, "Red"), get(&marks[0].1, "Blue")),
            (Some("255"), Some("94"))
        );
        assert_eq!(get(&marks[1].1, "Num"), Some("-1"));
        assert_eq!(get(&marks[1].1, "Red"), None);
        assert!(!xml.contains("<TEMPO"), "sem beatgrid, só os cues");
    }

    #[test]
    fn unix_paths_and_missing_beatgrid() {
        let mut t = track(2);
        t.path = "/home/dj/Music/a.mp3".into();
        t.format = "mp3".into();
        let xml = write_xml(&[t], &[], "DJPro");
        assert!(xml.contains("Location=\"file://localhost/home/dj/Music/a.mp3\""));
        assert!(!xml.contains("<TEMPO"));
        well_formed(&xml);
    }

    #[test]
    fn playlists_mirror_folders() {
        let entries = [
            (1, "House/120-129/a.mp3"),
            (2, "House/120-129/b.mp3"),
            (3, "House/130-139/c.mp3"),
            (4, "Techno/d.mp3"),
            (5, "solta.mp3"),
        ];
        let nodes = playlists_from_paths(&entries, "Outras");
        assert_eq!(
            nodes,
            vec![
                Node::Playlist {
                    name: "Outras".into(),
                    tracks: vec![5]
                },
                Node::Folder {
                    name: "House".into(),
                    children: vec![
                        Node::Playlist {
                            name: "120-129".into(),
                            tracks: vec![1, 2]
                        },
                        Node::Playlist {
                            name: "130-139".into(),
                            tracks: vec![3]
                        },
                    ],
                },
                Node::Playlist {
                    name: "Techno".into(),
                    tracks: vec![4]
                },
            ]
        );
        let xml = write_xml(&[track(1)], &nodes, "DJPro");
        let els = well_formed(&xml);
        let playlists: Vec<_> = els
            .iter()
            .filter(|(n, a)| n == "NODE" && get(a, "Type") == Some("1"))
            .collect();
        assert_eq!(playlists.len(), 4);
        assert_eq!(get(&playlists[1].1, "Entries"), Some("2"));
        let keys = els
            .iter()
            .filter(|(n, _)| n == "TRACK" && els.iter().any(|_| true))
            .count();
        assert!(keys >= 5);
    }

    #[test]
    fn mixed_folder_keeps_loose_files_in_their_own_playlist() {
        let entries = [(1, "A/x.mp3"), (2, "A/B/y.mp3")];
        let nodes = playlists_from_paths(&entries, "Outras");
        assert_eq!(
            nodes,
            vec![Node::Folder {
                name: "A".into(),
                children: vec![
                    Node::Playlist {
                        name: "Outras".into(),
                        tracks: vec![1]
                    },
                    Node::Playlist {
                        name: "B".into(),
                        tracks: vec![2]
                    },
                ],
            }]
        );
    }

    #[test]
    fn control_characters_are_dropped() {
        assert_eq!(esc("a\u{1}b&"), "ab&amp;");
    }
}
