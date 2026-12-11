//! Gera o **pendrive de diagnóstico** (issues #85/A7 e #97/A19): faixas curtas de metrônomo em BPM
//! conhecido, uma por caso do checklist de compatibilidade, com nomes autoexplicativos, mais um
//! relatório em Markdown para anotar o resultado em cada CDJ/XDJ.
//!
//! ```text
//! cargo run --release -p djpro-pendrive --example pendrive_diagnostico -- \
//!     <pasta de saída> [--config <exportação real do Rekordbox>] [--ffmpeg <caminho>] \
//!     [--alterar ARQUIVO@DESLOCAMENTO=VALOR]
//! ```
//!
//! Saída (a pasta precisa estar vazia ou não existir): `RELATORIO.md` e, uma pasta por variante,
//! o conteúdo para copiar na raiz de um pendrive **novo** (FAT32, MBR):
//!
//! - `A-sem-configuracao`: só biblioteca, análises e áudios;
//! - `B-com-copias-reais` (com `--config`): A mais cópias, sem alterar, de `DEVSETTING.DAT`,
//!   `MYSETTING*.DAT`, `DJMMYSETTING.DAT`, `USBANLZ/USBMNG.DAT` e da pasta `CDJ/`;
//! - `C-valor-alterado` (com `--config`): B com **um byte** mudado e o CRC16 recalculado.
//!
//! WAV e AIFF são gerados direto; MP3, FLAC, AAC e ALAC precisam do `ffmpeg` (sem ele essas
//! faixas ficam de fora e o relatório diz quais).
//!
//! Não é o fluxo do produto: não grava marcador (`.djpro/`), então o DJPro **não** aceita abrir
//! esse pendrive depois (spec §14.2.8). Serve só para o teste em hardware. Nada aqui lê ou grava
//! em biblioteca do Rekordbox; `--config` só **lê** a pasta que o DJ apontar.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    reason = "ferramenta de diagnóstico: valores pequenos e saída para o terminal"
)]

mod audio;
mod config;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use audio::{Pcm, Segment};
use djpro_pendrive::{
    anlz::BeatGrid,
    compose::{ComposeInput, ComposeTrack, Composed, compose},
    cues::Cue,
    model::{ExportPlaylist, ExportTrack},
    mp3,
    settings::DeviceSettings,
    waveform::WaveformBuilder,
};
use sha2::{Digest, Sha256};

/// Duração de cada faixa de teste.
const DURATION_MS: f64 = 24_000.0;
const ARTIST: &str = "DJPro Diagnostico";

enum Kind {
    Wav(Pcm, bool),
    Aiff(Pcm),
    /// Passa pelo `ffmpeg`: extensão e argumentos de saída.
    Ffmpeg(&'static str, &'static [&'static str]),
}

struct Case {
    title: &'static str,
    /// Nome do arquivo sem extensão, se diferente do título.
    file_stem: Option<&'static str>,
    artist: &'static str,
    kind: Kind,
    rate: u32,
    /// Profundidade gravada no banco (0 = não se aplica).
    depth: u16,
    bpm: f64,
    first_ms: f64,
    /// Só para andamento variável: `(bpm do 2º trecho, instante da troca em ms)`.
    change: Option<(f64, f64)>,
    key: &'static str,
    genre: &'static str,
    /// O que olhar no aparelho.
    check: &'static str,
    /// Linha da tabela D do relatório de compatibilidade.
    row: &'static str,
    cues: bool,
}

impl Case {
    fn new(title: &'static str, kind: Kind, rate: u32, depth: u16) -> Self {
        Self {
            title,
            file_stem: None,
            artist: ARTIST,
            kind,
            rate,
            depth,
            bpm: 120.0,
            first_ms: 0.0,
            change: None,
            key: "Am",
            genre: "Teste",
            check: "Carrega e toca; o clique acompanha a grade",
            row: "Formatos que tocam",
            cues: false,
        }
    }
    fn tempo(mut self, bpm: f64, key: &'static str, genre: &'static str) -> Self {
        self.bpm = bpm;
        self.key = key;
        self.genre = genre;
        self
    }
}

fn cases() -> Vec<Case> {
    let mut v = vec![
        Case::new(
            "01 MP3 44k CBR",
            Kind::Ffmpeg("mp3", &["-c:a", "libmp3lame", "-b:a", "192k"]),
            44_100,
            16,
        )
        .tempo(120.0, "Am", "House"),
        Case::new(
            "02 MP3 44k VBR",
            Kind::Ffmpeg("mp3", &["-c:a", "libmp3lame", "-q:a", "2"]),
            44_100,
            16,
        )
        .tempo(124.0, "Em", "House"),
        Case::new(
            "03 MP3 48k CBR",
            Kind::Ffmpeg(
                "mp3",
                &["-c:a", "libmp3lame", "-b:a", "192k", "-ar", "48000"],
            ),
            48_000,
            16,
        )
        .tempo(128.0, "C", "Techno"),
        Case::new("04 WAV 16b 44k", Kind::Wav(Pcm::Int16, false), 44_100, 16)
            .tempo(126.0, "F#m", "Techno"),
        Case::new("05 WAV 24b 48k", Kind::Wav(Pcm::Int24, false), 48_000, 24)
            .tempo(122.0, "Bb", "House"),
        Case::new(
            "06 WAV 24b 48k EXTENSIBLE",
            Kind::Wav(Pcm::Int24, true),
            48_000,
            24,
        )
        .tempo(130.0, "Dm", "Trance"),
        Case::new("07 WAV 24b 96k", Kind::Wav(Pcm::Int24, false), 96_000, 24)
            .tempo(118.0, "G", "Disco"),
        Case::new(
            "08 WAV float32 48k",
            Kind::Wav(Pcm::Float32, false),
            48_000,
            32,
        )
        .tempo(132.0, "Gm", "Trance"),
        Case::new("09 AIFF 16b 44k", Kind::Aiff(Pcm::Int16), 44_100, 16).tempo(110.0, "D", "Funk"),
        Case::new("10 AIFF 24b 48k", Kind::Aiff(Pcm::Int24), 48_000, 24).tempo(100.0, "Fm", "Funk"),
        Case::new(
            "11 FLAC 16b 44k",
            Kind::Ffmpeg("flac", &["-c:a", "flac", "-sample_fmt", "s16"]),
            44_100,
            16,
        )
        .tempo(124.0, "Ebm", "House"),
        Case::new(
            "12 FLAC 24b 96k",
            Kind::Ffmpeg(
                "flac",
                &["-c:a", "flac", "-sample_fmt", "s32", "-ar", "96000"],
            ),
            96_000,
            24,
        )
        .tempo(126.0, "B", "House"),
        Case::new(
            "13 ALAC 44k",
            Kind::Ffmpeg("m4a", &["-c:a", "alac"]),
            44_100,
            16,
        )
        .tempo(128.0, "Cm", "Techno"),
        Case::new(
            "14 AAC 44k",
            Kind::Ffmpeg("m4a", &["-c:a", "aac", "-b:a", "256k"]),
            44_100,
            16,
        )
        .tempo(122.0, "A", "Pop"),
    ];

    let mut accents = Case::new("15 Ação ç é ñ ü", Kind::Wav(Pcm::Int16, false), 44_100, 16)
        .tempo(120.0, "Abm", "Forró");
    accents.artist = "Beyoncé Çã";
    accents.row = "Acentos no nome";
    accents.check = "Título, artista e arquivo com acentos aparecem certos e a faixa carrega";
    v.push(accents);

    // Mesmo texto, mas com acento decomposto (NFD), como vem de macOS e de alguns downloads.
    let mut nfd = Case::new("16 Cafe NFD", Kind::Wav(Pcm::Int16, false), 44_100, 16)
        .tempo(121.0, "Bm", "Forró");
    nfd.file_stem = Some("16 Cafe\u{0301} NFD a\u{0303}");
    nfd.row = "Acentos no nome";
    nfd.check = "Nome de arquivo com acento decomposto (NFD): carrega? (G8)";
    v.push(nfd);

    let mut long = Case::new("17 Nome longo", Kind::Wav(Pcm::Int16, false), 44_100, 16)
        .tempo(123.0, "E", "House");
    long.file_stem = Some(
        "17 Nome de arquivo muito longo para testar o limite do aparelho com mais de oitenta caracteres ok",
    );
    long.row = "Acentos no nome";
    long.check =
        "Arquivo com nome de mais de 80 caracteres carrega (E-8709 indica texto desalinhado)";
    v.push(long);

    let mut offset = Case::new(
        "18 Primeira batida em 350 ms",
        Kind::Wav(Pcm::Int16, false),
        44_100,
        16,
    )
    .tempo(120.0, "Gm", "Teste");
    offset.first_ms = 350.0;
    offset.row = "Grade alinhada (BPM da tag)";
    offset.check = "Grade começa no 1º clique (350 ms), não em 0 ms: SYNC e quantize batem (G2)";
    v.push(offset);

    let mut var = Case::new(
        "19 Andamento variavel 120 para 140",
        Kind::Wav(Pcm::Int16, false),
        44_100,
        16,
    )
    .tempo(120.0, "F", "Teste");
    var.change = Some((140.0, 12_000.0));
    var.row = "Grade alinhada (BPM da tag)";
    var.check = "Grade fixa em 120: após 12 s o clique foge da grade (esperado, G14)";
    v.push(var);

    let mut cues = Case::new(
        "20 Cues A-H memoria laco",
        Kind::Wav(Pcm::Int16, false),
        44_100,
        16,
    )
    .tempo(120.0, "Dbm", "Teste");
    cues.first_ms = 500.0;
    cues.cues = true;
    cues.row = "Hot cues / memória / laço";
    cues.check = "8 hot cues A–H (cada 4 batidas), 2 cues de memória e 1 laço de 4 batidas";
    v.push(cues);

    // Tom: tom com bemol, a grafia que mais divergia (G1).
    let mut keys = Case::new("21 Tom Db", Kind::Wav(Pcm::Int16, false), 44_100, 16)
        .tempo(125.0, "Db", "Teste");
    keys.row = "Tom / BPM / Gênero corretos";
    keys.check = "Coluna TOM mostra Db (nome com bemol, G1)";
    v.push(keys);

    for c in &mut v[..14] {
        c.check = match c.rate {
            96_000 => {
                "Carrega? Só CDJ-2000NXS2/3000/3000X aceitam 96 kHz; onda acompanha até o fim"
            }
            _ => "Carrega e toca; onda acompanha o áudio até o fim",
        };
    }
    v
}

/// Dia de hoje (`AAAA-MM-DD`, UTC) sem depender de outra biblioteca.
fn today() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400)
        .cast_signed();
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

struct Built {
    track: ComposeTrack,
    file_name: String,
    format: String,
    sha: String,
}

/// Gera o áudio do caso em `work` e monta a faixa (decodifica de volta para as ondas).
fn build(
    case: &Case,
    id: u32,
    work: &Path,
    ffmpeg: Option<&str>,
    date: &str,
) -> Result<Built, String> {
    let segments = match case.change {
        Some((bpm2, at)) => vec![
            Segment {
                bpm: case.bpm,
                until_ms: at,
            },
            Segment {
                bpm: bpm2,
                until_ms: DURATION_MS,
            },
        ],
        None => vec![Segment {
            bpm: case.bpm,
            until_ms: DURATION_MS,
        }],
    };
    let beats = audio::beat_times(case.first_ms, &segments);
    let mono = audio::click_track(case.rate, DURATION_MS, &beats);
    let stem = case.file_stem.unwrap_or(case.title);
    let (ext, format) = match &case.kind {
        Kind::Wav(pcm, ext) => (
            "wav",
            format!("WAV {pcm:?}{}", if *ext { " EXTENSIBLE" } else { "" }),
        ),
        Kind::Aiff(pcm) => ("aiff", format!("AIFF {pcm:?}")),
        Kind::Ffmpeg(ext, _) => (*ext, (*ext).to_uppercase()),
    };
    let path = work.join(format!("{stem}.{ext}"));
    match &case.kind {
        Kind::Wav(pcm, extensible) => {
            std::fs::write(&path, audio::wav(&mono, case.rate, *pcm, *extensible))
                .map_err(|e| e.to_string())
        }
        Kind::Aiff(pcm) => {
            std::fs::write(&path, audio::aiff(&mono, case.rate, *pcm)).map_err(|e| e.to_string())
        }
        Kind::Ffmpeg(_, args) => {
            let ff = ffmpeg.ok_or("ffmpeg não encontrado")?;
            let tmp = work.join(format!("tmp-{id}.wav"));
            std::fs::write(&tmp, audio::wav(&mono, case.rate, Pcm::Float32, false))
                .map_err(|e| e.to_string())?;
            let r = audio::ffmpeg_convert(ff, &tmp, &path, args);
            let _ = std::fs::remove_file(&tmp);
            r
        }
    }
    .map_err(|e| format!("gravar {}: {e}", path.display()))?;

    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let mut builder: Option<WaveformBuilder> = None;
    let mut frames = 0_u64;
    let mut rate = 0;
    djpro_audio::decode_interleaved(&path, |block, channels, sample_rate| {
        rate = sample_rate;
        frames += (block.len() / channels) as u64;
        builder
            .get_or_insert_with(|| WaveformBuilder::new(sample_rate).unwrap())
            .push_interleaved(block, channels);
    })
    .map_err(|e| format!("decodificar: {e}"))?;
    let waveforms = builder
        .ok_or("áudio vazio")?
        .finish()
        .map_err(|e| e.to_string())?;
    let duration_ms = u32::try_from(frames * 1000 / u64::from(rate)).unwrap_or(u32::MAX);
    let grid = BeatGrid::constant(case.bpm, case.first_ms, duration_ms);

    let mut cues = Vec::new();
    if case.cues {
        let beat = 60_000.0 / case.bpm;
        for n in 0..8_u8 {
            cues.push(Cue {
                slot: n + 1,
                start_ms: (case.first_ms + f64::from(n) * 4.0 * beat).round() as u32,
                comment: format!("Cue {}", char::from(b'A' + n)),
                ..Cue::default()
            });
        }
        for beats_in in [2.0, 34.0] {
            cues.push(Cue {
                slot: 0,
                start_ms: (case.first_ms + beats_in * beat).round() as u32,
                ..Cue::default()
            });
        }
        cues.push(Cue {
            slot: 0,
            start_ms: (case.first_ms + 36.0 * beat).round() as u32,
            end_ms: Some((case.first_ms + 40.0 * beat).round() as u32),
            ..Cue::default()
        });
    }

    let seconds = duration_ms / 1000;
    let kbps = (bytes.len() as u64 * 8 / u64::from(duration_ms.max(1))) as u32;
    let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
    Ok(Built {
        track: ComposeTrack {
            meta: ExportTrack {
                id,
                title: case.title.to_owned(),
                artist: case.artist.to_owned(),
                genre: case.genre.to_owned(),
                key: Some(case.key.to_owned()),
                tempo_x100: (case.bpm * 100.0).round() as u32,
                duration_secs: u16::try_from(seconds).unwrap_or(u16::MAX),
                sample_rate: rate,
                sample_depth: case.depth,
                bitrate: kbps,
                file_size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
                track_number: id,
                date_added: date.to_owned(),
                cues,
                ..ExportTrack::default()
            },
            source: path,
            grid,
            waveforms,
            mp3_samples: mp3::scan(&bytes).map(|i| i.total_samples()),
        },
        file_name,
        format,
        sha: sha(&bytes),
    })
}

fn write_variant(
    root: &Path,
    composed: &Composed,
    extra: &[config::CopiedFile],
) -> std::io::Result<()> {
    for f in &composed.files {
        let dest = root.join(&f.path);
        std::fs::create_dir_all(dest.parent().unwrap())?;
        std::fs::write(dest, &f.bytes)?;
    }
    for c in &composed.audio_copies {
        let dest = root.join(&c.to);
        std::fs::create_dir_all(dest.parent().unwrap())?;
        std::fs::copy(&c.from, dest)?;
    }
    for f in extra {
        let dest = root.join(&f.path);
        std::fs::create_dir_all(dest.parent().unwrap())?;
        std::fs::write(dest, &f.bytes)?;
    }
    Ok(())
}

struct Args {
    out: PathBuf,
    config: Option<PathBuf>,
    ffmpeg: String,
    alter: Option<config::AlterRequest>,
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let mut out = None;
    let mut args = Args {
        out: PathBuf::new(),
        config: None,
        ffmpeg: "ffmpeg".into(),
        alter: None,
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--config" => {
                args.config = Some(it.next().ok_or("--config precisa de uma pasta")?.into());
            }
            "--ffmpeg" => args.ffmpeg = it.next().ok_or("--ffmpeg precisa de um caminho")?,
            "--alterar" => {
                args.alter = Some(config::parse_alter(
                    &it.next().ok_or("--alterar precisa de um valor")?,
                )?);
            }
            "-h" | "--help" => return Err(String::new()),
            _ if out.is_none() => out = Some(PathBuf::from(a)),
            _ => return Err(format!("argumento inesperado: {a}")),
        }
    }
    args.out = out.ok_or("informe a pasta de saída")?;
    Ok(args)
}

const USAGE: &str = "uso: pendrive_diagnostico <pasta de saída> [--config <exportação real>] \
[--ffmpeg <caminho>] [--alterar ARQUIVO@DESLOCAMENTO=VALOR]";

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{e}");
            }
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if args.out.exists() {
        assert!(
            std::fs::read_dir(&args.out).unwrap().next().is_none(),
            "a pasta de saída precisa estar vazia"
        );
    }
    let work = args.out.join("_trabalho");
    std::fs::create_dir_all(&work).unwrap();
    let date = today();
    let ffmpeg_version = audio::ffmpeg_version(&args.ffmpeg);
    let ffmpeg = ffmpeg_version.as_ref().map(|_| args.ffmpeg.as_str());
    if ffmpeg.is_none() {
        eprintln!("aviso: ffmpeg não encontrado; MP3, FLAC, AAC e ALAC ficam de fora");
    }

    // Faixas.
    let all = cases();
    let mut built: Vec<(usize, Built)> = Vec::new();
    let mut failed: Vec<(&str, String)> = Vec::new();
    for (i, case) in all.iter().enumerate() {
        let id = u32::try_from(i + 1).unwrap();
        match build(case, id, &work, ffmpeg, &date) {
            Ok(b) => {
                println!("{}: ok", case.title);
                built.push((i, b));
            }
            Err(e) => {
                eprintln!("{}: PULADA ({e})", case.title);
                failed.push((case.title, e));
            }
        }
    }
    assert!(!built.is_empty(), "nenhuma faixa gerada");

    let ids: Vec<u32> = built.iter().map(|(_, b)| b.track.meta.id).collect();
    let formats: Vec<u32> = ids.iter().copied().filter(|&id| id <= 14).collect();
    let others: Vec<u32> = ids.iter().copied().filter(|&id| id > 14).collect();
    let accents: Vec<u32> = ids
        .iter()
        .copied()
        .filter(|&id| (15..=17).contains(&id))
        .collect();
    let playlist = |id, parent_id, name: &str, is_folder, track_ids: Vec<u32>| ExportPlaylist {
        id,
        parent_id,
        name: name.to_owned(),
        is_folder,
        track_ids,
    };
    let playlists = vec![
        playlist(1, 0, "Diagnostico", true, vec![]),
        playlist(2, 1, "Todas as faixas", false, ids.clone()),
        playlist(3, 1, "Formatos de audio", false, formats),
        playlist(4, 1, "Grade cues e nomes", false, others),
        playlist(5, 0, "Acentos çãé", false, accents),
    ];
    let composed = compose(&ComposeInput {
        device_name: "DJPRO-DIAG".into(),
        created_date: date.clone(),
        master_db_id: 1,
        tracks: built.iter().map(|(_, b)| b.track.clone()).collect(),
        playlists,
        reserved_paths: Vec::new(),
        volume_root: None,
        device_settings: None,
    })
    .expect("compor");

    // Variantes.
    let mut variants: Vec<(String, &str)> =
        vec![("A-sem-configuracao".into(), "sem arquivos de configuração")];
    let mut report_config = String::new();
    let mut extra_b: Vec<config::CopiedFile> = Vec::new();
    let mut extra_c: Vec<config::CopiedFile> = Vec::new();
    if let Some(cfg) = &args.config {
        let got = config::collect(cfg).unwrap_or_else(|e| panic!("ler {}: {e}", cfg.display()));
        extra_b.clone_from(&got.files);
        extra_c = got.files;
        variants.push((
            "B-com-copias-reais".into(),
            "cópias idênticas de uma exportação real",
        ));
        let alteration = config::alter(&mut extra_c, args.alter.as_ref());
        if alteration.is_some() {
            variants.push((
                "C-valor-alterado".into(),
                "um valor alterado, CRC recalculado",
            ));
        }
        let _ = writeln!(
            report_config,
            "Origem das cópias: `{}` (só lida, nunca alterada).\n",
            cfg.display()
        );
        report_config.push_str("| Arquivo no pendrive | Bytes | SHA-256 |\n|---|---|---|\n");
        for f in &extra_b {
            let _ = writeln!(
                report_config,
                "| `{}` | {} | `{}` |",
                f.path,
                f.bytes.len(),
                &sha(&f.bytes)[..16]
            );
        }
        for m in &got.missing {
            let _ = writeln!(report_config, "| `{m}` | não encontrado | — |");
        }
        report_config.push('\n');
        for (path, check) in &got.checks {
            let _ = match check {
                Ok(()) => writeln!(report_config, "- `{path}` passa na conferência da #89."),
                Err(e) => writeln!(
                    report_config,
                    "- `{path}` **recusado pela conferência da #89** ({e}); copiado igual mesmo assim."
                ),
            };
        }
        match &alteration {
            Some(a) => {
                let _ = writeln!(
                    report_config,
                    "\n**Variante C:** em `{}`, o byte no deslocamento `0x{:x}` ({}) passou de `0x{:02x}` para `0x{:02x}` e o CRC16 foi de `0x{:04x}` para `0x{:04x}`. Todo o resto é idêntico à B. **Anote o que o aparelho mostra de diferente** (por exemplo tipo de onda, formato do tom ou cor): é isso que diz se o pendrive manda.",
                    a.path, a.offset, a.offset, a.before, a.after, a.crc_before, a.crc_after
                );
            }
            None => report_config.push_str(
                "\n**Variante C não gerada:** nenhum arquivo de ajuste passa na conferência da #89 (`settings::SettingsFile::validate`) (ou o deslocamento pedido está fora do corpo). Nada foi alterado. Use `--alterar ARQUIVO@DESLOCAMENTO=VALOR` com um arquivo cujo CRC confira.\n",
            ),
        }
    } else {
        report_config.push_str("`--config` não informado: só a variante A foi gerada. Para B e C, aponte a pasta de uma exportação real do Rekordbox (a raiz de um pendrive exportado).\n");
    }

    let mut db_rows = String::new();
    for (dir, _) in &variants {
        let root = args.out.join(dir);
        let extra: &[config::CopiedFile] = match dir.as_bytes()[0] {
            b'B' => &extra_b,
            b'C' => &extra_c,
            _ => &[],
        };
        // Ajustes que passam na conferência da #89 vão para `PIONEER/<nome>` (o mesmo lugar do
        // compositor); o resto (USBMNG, `CDJ/`, ajuste recusado) é copiado igual onde estava. Os
        // bancos são compostos **uma vez**: o `exportLibrary.db` muda a cada composição (sal da
        // cifra), e as variantes só podem diferir nos arquivos de configuração.
        let (settings, mut rest) = config::split_settings(extra);
        for f in settings.iter().flat_map(DeviceSettings::files) {
            rest.push(config::CopiedFile {
                path: format!("PIONEER/{}", f.kind().file_name()),
                bytes: f.bytes().to_vec(),
            });
        }
        write_variant(&root, &composed, &rest).unwrap();

        for db in ["export.pdb", "exportLibrary.db"] {
            let bytes = std::fs::read(root.join("PIONEER/rekordbox").join(db)).unwrap();
            let _ = writeln!(
                db_rows,
                "| `{dir}` | `{db}` | {} | `{}` |",
                bytes.len(),
                &sha(&bytes)[..16]
            );
        }
        println!("{dir}: gravado");
    }
    // Confere a leitura de volta da variante A.
    let a = args.out.join("A-sem-configuracao/PIONEER/rekordbox");
    let pdb = djpro_pendrive::pdb::library::read_export_pdb(
        &std::fs::read(a.join("export.pdb")).unwrap(),
    )
    .unwrap();
    let one = djpro_pendrive::onelibrary::db::read_export_library(
        &std::fs::read(a.join("exportLibrary.db")).unwrap(),
    )
    .unwrap();
    assert_eq!(pdb.tracks.len(), built.len());
    assert_eq!(one.tracks.len(), built.len());
    std::fs::remove_dir_all(&work).unwrap();

    // Relatório.
    let mut r = String::new();
    let _ = writeln!(r, "# Pendrive de diagnóstico do DJPro\n");
    let _ = writeln!(
        r,
        "- Gerado em {date} pelo DJPro {} (`pendrive_diagnostico`).",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(
        r,
        "- ffmpeg: {}.",
        ffmpeg_version
            .as_deref()
            .unwrap_or("não encontrado (faixas MP3/FLAC/AAC/ALAC não geradas)")
    );
    let _ = writeln!(
        r,
        "- {} faixas de {DURATION_MS:.0} ms cada; clique de 1 kHz em cada batida e de 2 kHz no tempo 1 de cada compasso; primeira batida e BPM conhecidos, então a grade gravada é **exata** (qualquer desalinho no aparelho é do aparelho ou do formato, não da detecção).",
        built.len()
    );
    let _ = writeln!(
        r,
        "- Biblioteca com `export.pdb` e `exportLibrary.db`, análises (grade, ondas, cues), playlists aninhadas (pasta `Diagnostico`) e uma playlist na raiz com acentos.\n"
    );
    let _ = writeln!(
        r,
        "> **Só para teste.** Este pendrive não tem o marcador do DJPro (`.djpro/`): o DJPro não o abre nem grava nele (spec §14.2.8). Não use o Rekordbox nem o DJPro para alterá-lo durante o teste.\n"
    );
    let _ = writeln!(r, "## Como usar\n");
    let _ = writeln!(
        r,
        "1. Formate um pendrive **novo** em FAT32 com partição MBR (não GPT; exFAT não é lido por CDJ-2000, NXS e XDJ-RX2)."
    );
    let _ = writeln!(
        r,
        "2. Copie o **conteúdo** de uma pasta de variante para a raiz do pendrive (uma variante por pendrive)."
    );
    let _ = writeln!(
        r,
        "3. Em cada aparelho, teste na ordem: **A**, **B**, **C**. Anote o firmware do aparelho."
    );
    let _ = writeln!(
        r,
        "4. Em cada faixa, confira a coluna \"O que olhar\" e preencha a tabela do fim.\n"
    );
    let _ = writeln!(r, "## Variantes\n");
    for (dir, what) in &variants {
        let _ = writeln!(r, "- `{dir}`: {what}.");
    }
    let _ = writeln!(r, "\n## Faixas\n");
    let _ = writeln!(
        r,
        "| Nº | Título | Arquivo | Formato | Taxa | Bits | BPM | 1ª batida (ms) | Tom | Linha da tabela D | O que olhar | SHA-256 |"
    );
    let _ = writeln!(r, "|---|---|---|---|---|---|---|---|---|---|---|---|");
    for (i, b) in &built {
        let c = &all[*i];
        let _ = writeln!(
            r,
            "| {} | {} | `Contents/{}/{}` | {} | {} Hz | {} | {} | {:.0} | {} | {} | {} | `{}` |",
            b.track.meta.id,
            c.title,
            c.artist,
            b.file_name,
            b.format,
            c.rate,
            c.depth,
            c.bpm,
            c.first_ms,
            c.key,
            c.row,
            c.check,
            &b.sha[..16]
        );
    }
    if !failed.is_empty() {
        let _ = writeln!(r, "\n### Faixas não geradas\n");
        for (t, why) in &failed {
            let _ = writeln!(r, "- **{t}**: {why}");
        }
    }
    let _ = writeln!(r, "\n## Cobertura da tabela D (compatibilidade)\n");
    let rows = [
        (
            "Pendrive reconhecido",
            "a raiz do pendrive abre e mostra `DJPRO-DIAG`",
        ),
        (
            "Playlists aparecem",
            "pasta `Diagnostico` (3 playlists) e playlist `Acentos çãé` na raiz",
        ),
        (
            "Tom / BPM / Gênero corretos",
            "todas as faixas (cada uma com tom, BPM e gênero conhecidos; a 21 cobre `Db`, a 20 `Dbm` e a 15 `Abm`)",
        ),
        ("Formatos que tocam", "faixas 01 a 14"),
        (
            "Grade alinhada (BPM da tag)",
            "18 (1ª batida em 350 ms) e 19 (andamento variável)",
        ),
        (
            "Onda acompanha",
            "05, 07, 12 (48 e 96 kHz), 02 (MP3 VBR) e 01 (MP3 CBR)",
        ),
        ("Hot cues / memória / laço", "20"),
        ("Acentos no nome", "15, 16 (NFD) e 17 (nome longo)"),
        (
            "Controle (Rekordbox) igual?",
            "exporte as mesmas faixas pelo Rekordbox num pendrive de controle e compare (fora deste comando)",
        ),
        ("Firmware", "anote na tabela do fim"),
    ];
    for (row, tracks) in rows {
        let _ = writeln!(r, "- **{row}**: {tracks}.");
    }
    let _ = writeln!(r, "\n## Arquivos de configuração (variantes B e C)\n");
    r.push_str(&report_config);
    let _ = writeln!(
        r,
        "\n## Bancos gravados\n\n| Variante | Arquivo | Bytes | SHA-256 |\n|---|---|---|---|"
    );
    r.push_str(&db_rows);
    let _ = writeln!(
        r,
        "\nLeitura de volta conferida: {} faixas em cada banco.",
        pdb.tracks.len()
    );
    let _ = writeln!(r, "\n## Resultado por aparelho\n");
    let _ = writeln!(
        r,
        "Preencha uma linha por aparelho e variante (reconheceu? playlists? tom/BPM? formatos que falham? grade? onda? cues? acentos? o que mudou na C?).\n"
    );
    let _ = writeln!(
        r,
        "| Aparelho | Firmware | Variante | Reconhece | Playlists | Tom/BPM/Gênero | Formatos que falham | Grade | Onda | Cues | Acentos | Observações |"
    );
    let _ = writeln!(r, "|---|---|---|---|---|---|---|---|---|---|---|---|");
    for dev in [
        "CDJ-2000",
        "CDJ-2000NXS",
        "CDJ-2000NXS2",
        "CDJ-3000",
        "CDJ-3000X",
        "XDJ-RX2",
        "XDJ-RX3",
        "XDJ-RR",
    ] {
        for (dir, _) in &variants {
            let _ = writeln!(r, "| {dev} | | {} | | | | | | | | | |", &dir[..1]);
        }
    }
    std::fs::write(args.out.join("RELATORIO.md"), r).unwrap();
    println!("Relatório: {}", args.out.join("RELATORIO.md").display());
}
