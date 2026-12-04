//! Leitura do `rekordbox.xml` (spec §14.2): metadados, nota, tom, BPM, beatgrid e cues de cada
//! faixa da coleção. As playlists ainda não são lidas.

use std::path::PathBuf;

use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};

use crate::{Error, rekordbox::CuePoint};

/// Faixa lida da coleção.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    /// Caminho do arquivo (a partir do `Location`), com `/` e sem o prefixo `file://`.
    pub path: PathBuf,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub comments: Option<String>,
    pub mix: Option<String>,
    pub tonality: Option<String>,
    pub year: Option<i32>,
    pub bpm: Option<f64>,
    /// Estrelas 0–5 (o Rekordbox usa 0–255).
    pub rating: u8,
    pub first_beat_ms: Option<f64>,
    pub cues: Vec<CuePoint>,
}

/// Decodifica `%XX` (UTF-8). Um `%` solto fica como está.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `file://localhost/C:/Musicas/a%20b.mp3` → `C:/Musicas/a b.mp3`; em Unix, `/home/x/a.mp3`.
#[must_use]
pub fn path_from_location(loc: &str) -> PathBuf {
    let rest = loc
        .strip_prefix("file://localhost")
        .or_else(|| loc.strip_prefix("file://"))
        .unwrap_or(loc);
    let decoded = percent_decode(rest);
    // `/C:/...` (Windows): tira a barra inicial antes da letra do drive.
    let b = decoded.as_bytes();
    let trimmed = if b.len() > 2 && b[0] == b'/' && b[2] == b':' && b[1].is_ascii_alphabetic() {
        &decoded[1..]
    } else {
        decoded.as_str()
    };
    PathBuf::from(trimmed)
}

fn attrs(e: &BytesStart<'_>) -> Result<Vec<(String, String)>, Error> {
    e.attributes()
        .map(|a| {
            let a = a.map_err(|x| Error::Parse(x.to_string()))?;
            Ok((
                String::from_utf8_lossy(a.key.as_ref().as_bytes()).into_owned(),
                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map_err(|x| Error::Parse(x.to_string()))?
                    .into_owned(),
            ))
        })
        .collect()
}

fn get<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> {
    a.iter()
        .find(|(n, _)| n == k)
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

fn text(a: &[(String, String)], k: &str) -> Option<String> {
    get(a, k).map(str::to_owned)
}

fn track_from(a: &[(String, String)]) -> Imported {
    let rating = get(a, "Rating")
        .and_then(|r| r.parse::<u32>().ok())
        .map_or(0, |r| ((r + 25) / 51).min(5));
    Imported {
        path: path_from_location(get(a, "Location").unwrap_or_default()),
        title: text(a, "Name"),
        artist: text(a, "Artist"),
        album: text(a, "Album"),
        genre: text(a, "Genre"),
        comments: text(a, "Comments"),
        mix: text(a, "Mix"),
        tonality: text(a, "Tonality"),
        year: get(a, "Year")
            .and_then(|y| y.parse().ok())
            .filter(|y| (1900..=2100).contains(y)),
        bpm: get(a, "AverageBpm")
            .and_then(|b| b.parse().ok())
            .filter(|b: &f64| *b > 0.0),
        rating: u8::try_from(rating).unwrap_or(0),
        first_beat_ms: None,
        cues: Vec::new(),
    }
}

fn cue_from(a: &[(String, String)]) -> Option<CuePoint> {
    // Cues simples (Type 0) e loops (Type 4, com `End`). Os demais tipos (fade, load) ficam de fora.
    let kind = get(a, "Type").unwrap_or("0");
    if kind != "0" && kind != "4" {
        return None;
    }
    let start: f64 = get(a, "Start")?.parse().ok()?;
    #[allow(clippy::cast_possible_truncation)]
    let end_ms = if kind == "4" {
        let end: f64 = get(a, "End")?.parse().ok()?;
        (end > start).then(|| (end * 1000.0).round() as i64)
    } else {
        None
    };
    if kind == "4" && end_ms.is_none() {
        return None;
    }
    let num: i32 = get(a, "Num").and_then(|n| n.parse().ok()).unwrap_or(-1);
    let slot = u8::try_from(num).ok().filter(|n| *n < 8);
    let rgb = (|| {
        let r: u8 = get(a, "Red")?.parse().ok()?;
        let g: u8 = get(a, "Green")?.parse().ok()?;
        let b: u8 = get(a, "Blue")?.parse().ok()?;
        Some(format!("#{r:02X}{g:02X}{b:02X}"))
    })();
    #[allow(clippy::cast_possible_truncation)]
    Some(CuePoint {
        slot,
        start_ms: (start * 1000.0).round() as i64,
        end_ms,
        name: text(a, "Name"),
        color: rgb,
    })
}

/// Lê as faixas da coleção.
///
/// # Errors
/// XML malformado ou sem `DJ_PLAYLISTS`.
pub fn parse(xml: &str) -> Result<Vec<Imported>, Error> {
    let mut reader = Reader::from_str(xml);
    let mut out: Vec<Imported> = Vec::new();
    let mut in_collection = false;
    let mut current: Option<Imported> = None;
    let mut saw_root = false;
    loop {
        match reader
            .read_event()
            .map_err(|e| Error::Parse(e.to_string()))?
        {
            Event::Start(e) | Event::Empty(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref().as_bytes()).into_owned();
                match name.as_str() {
                    "DJ_PLAYLISTS" => saw_root = true,
                    "COLLECTION" => in_collection = true,
                    // Fora da coleção, os TRACK das playlists só têm `Key`.
                    "TRACK" if in_collection => {
                        if let Some(done) = current.take() {
                            out.push(done);
                        }
                        current = Some(track_from(&attrs(&e)?));
                    }
                    "TEMPO" => {
                        if let Some(t) = current.as_mut().filter(|t| t.first_beat_ms.is_none()) {
                            t.first_beat_ms = get(&attrs(&e)?, "Inizio")
                                .and_then(|i| i.parse::<f64>().ok())
                                .map(|s| s * 1000.0);
                        }
                    }
                    "POSITION_MARK" => {
                        if let (Some(t), Some(c)) = (current.as_mut(), cue_from(&attrs(&e)?)) {
                            t.cues.push(c);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) if e.name().as_ref().as_bytes() == b"COLLECTION" => {
                in_collection = false;
                if let Some(done) = current.take() {
                    out.push(done);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if let Some(done) = current.take() {
        out.push(done);
    }
    if saw_root {
        Ok(out)
    } else {
        Err(Error::Parse(
            "não é um rekordbox.xml (falta DJ_PLAYLISTS)".into(),
        ))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::rekordbox::{Track, write_xml};

    #[test]
    fn locations_decode_windows_unix_and_unicode() {
        assert_eq!(
            path_from_location("file://localhost/C:/M%C3%BAsicas/a%20b/Losing%20It.wav"),
            PathBuf::from("C:/Músicas/a b/Losing It.wav")
        );
        assert_eq!(
            path_from_location("file://localhost/home/dj/a.mp3"),
            PathBuf::from("/home/dj/a.mp3")
        );
        assert_eq!(
            path_from_location("file:///D:/x.mp3"),
            PathBuf::from("D:/x.mp3")
        );
        assert_eq!(percent_decode("100%"), "100%", "sinal solto não quebra");
    }

    #[test]
    fn round_trips_what_the_writer_produces() {
        let track = Track {
            id: 7,
            title: Some("Losing It & Co".into()),
            artist: Some("Fisher".into()),
            genre: Some("Tech House".into()),
            comments: Some("peak".into()),
            mix: Some("Extended Mix".into()),
            tonality: Some("8A".into()),
            format: "wav".into(),
            size: 10,
            year: Some(2018),
            bpm: Some(125.5),
            rating: 4,
            first_beat_ms: Some(196.0),
            path: PathBuf::from("C:\\Músicas\\a b\\Losing It.wav"),
            cues: vec![
                CuePoint {
                    slot: Some(2),
                    start_ms: 12_345,
                    name: Some("Drop".into()),
                    color: Some("#FF4D5E".into()),
                    ..CuePoint::default()
                },
                CuePoint {
                    slot: None,
                    start_ms: 60_000,
                    end_ms: Some(61_875),
                    ..CuePoint::default()
                },
            ],
            ..Default::default()
        };
        let xml = write_xml(&[track], &[], "DJPro");
        let got = parse(&xml).unwrap();
        assert_eq!(got.len(), 1);
        let t = &got[0];
        assert_eq!(t.path, PathBuf::from("C:/Músicas/a b/Losing It.wav"));
        assert_eq!(t.title.as_deref(), Some("Losing It & Co"));
        assert_eq!(
            (t.genre.as_deref(), t.tonality.as_deref(), t.mix.as_deref()),
            (Some("Tech House"), Some("8A"), Some("Extended Mix"))
        );
        assert_eq!((t.year, t.bpm, t.rating), (Some(2018), Some(125.5), 4));
        assert_eq!(t.first_beat_ms, Some(196.0));
        assert_eq!(t.cues.len(), 2);
        assert_eq!(
            t.cues[0],
            CuePoint {
                slot: Some(2),
                start_ms: 12_345,
                name: Some("Drop".into()),
                color: Some("#FF4D5E".into()),
                ..CuePoint::default()
            }
        );
        assert_eq!((t.cues[1].slot, t.cues[1].end_ms), (None, Some(61_875)));
    }

    #[test]
    fn reads_a_foreign_file_with_loops_ignoring_playlists() {
        let xml = r#"<?xml version="1.0"?>
<DJ_PLAYLISTS Version="1.0.0">
  <COLLECTION Entries="2">
    <TRACK TrackID="1" Name="A" Rating="255" Location="file://localhost/x/a.mp3" AverageBpm="0.00">
      <POSITION_MARK Name="" Type="4" Start="1.0" End="5.0" Num="-1"/>
      <POSITION_MARK Name="" Type="0" Start="2.5" Num="-1"/>
      <POSITION_MARK Name="" Type="4" Start="9.0" Num="-1"/>
      <POSITION_MARK Name="" Type="1" Start="3.0" Num="-1"/>
    </TRACK>
    <TRACK TrackID="2" Name="B" Rating="0" Location="file://localhost/x/b.mp3"/>
  </COLLECTION>
  <PLAYLISTS><NODE Type="0" Name="ROOT" Count="1"><NODE Name="P" Type="1" KeyType="0" Entries="1"><TRACK Key="1"/></NODE></NODE></PLAYLISTS>
</DJ_PLAYLISTS>"#;
        let got = parse(xml).unwrap();
        assert_eq!(got.len(), 2, "o TRACK da playlist não conta");
        assert_eq!((got[0].rating, got[0].bpm), (5, None));
        assert_eq!(
            got[0]
                .cues
                .iter()
                .map(|c| (c.start_ms, c.end_ms))
                .collect::<Vec<_>>(),
            [(1000, Some(5000)), (2500, None)],
            "loop sem fim e fade ficam de fora"
        );
        assert!(parse("<outro/>").is_err());
        assert!(parse("<DJ_PLAYLISTS><COLLECTION></DJ_PLAYLISTS>").is_err());
    }
}
