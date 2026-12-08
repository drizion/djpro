//! `djpro` — CLI headless. Toda funcionalidade do núcleo deve ser acessível por aqui
//! (automação, testes, suporte), mesmo antes de existir na interface.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use djpro_core::{
    jobs::{CancelToken, JobProgress, ProgressSink},
    workspace::Workspace,
};

#[derive(Debug, Parser)]
#[command(
    name = "djpro",
    version,
    about = "DJPro — gerenciador de biblioteca para DJs"
)]
struct Cli {
    /// Mais detalhes no log (-v, -vv).
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Cria uma área de trabalho (.djpro) e, opcionalmente, adiciona pastas de músicas.
    Init {
        /// Caminho do arquivo .djpro a criar.
        file: PathBuf,
        /// Nome da área de trabalho (padrão: nome do arquivo).
        #[arg(long)]
        name: Option<String>,
        /// Pasta(s) de músicas.
        #[arg(long = "source")]
        sources: Vec<PathBuf>,
    },
    /// Mostra a configuração de uma área de trabalho.
    Info { file: PathBuf },
    /// Lista módulos de automação e integrações disponíveis.
    Modules,
    /// Escaneia as pastas da área de trabalho (incremental) e mostra o resultado.
    Scan { file: PathBuf },
    /// Detecta BPM, tempo 1 e frases de um arquivo de áudio (sem área de trabalho).
    Bpm {
        file: PathBuf,
        #[arg(long, default_value_t = 75.0)]
        min: f64,
        #[arg(long, default_value_t = 165.0)]
        max: f64,
    },
    /// Detecta o tom de um arquivo de áudio (sem área de trabalho).
    Key { file: PathBuf },
    /// Mede loudness (LUFS, pico), energia 1–10 e o drop de um arquivo de áudio.
    Energy { file: PathBuf },
    /// Exporta metadados, cues, beatgrid e sugestões para um manifesto portátil (JSON).
    ExportManifest { file: PathBuf, out: PathBuf },
    /// Importa um manifesto: casa as faixas pela assinatura (não pelo nome ou pasta). Sem
    /// `--apply` só mostra o que mudaria.
    ImportManifest {
        file: PathBuf,
        manifest: PathBuf,
        /// Troca também valores diferentes (padrão: só preenche o que está vazio).
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Lê um pendrive do Rekordbox (somente leitura, experimental, spec §14.2.9) e mostra o que a
    /// importação traria para a biblioteca. Não grava nada, nem no pendrive nem na biblioteca.
    PendrivePreview {
        file: PathBuf,
        /// Raiz do pendrive (a pasta que tem `PIONEER` e `Contents`).
        pendrive: PathBuf,
    },
    /// Lista as fontes (pastas) da área de trabalho com seus números.
    Sources { file: PathBuf },
    /// Procura as faixas ausentes nas pastas indicadas e, com --apply, religa as que têm certeza.
    Relink {
        file: PathBuf,
        /// Pasta(s) onde procurar os arquivos movidos.
        #[arg(long = "roots", num_args = 1.., required = true)]
        roots: Vec<PathBuf>,
        /// Aplica as correspondências exatas (por conteúdo e sem concorrente). Sem isso, só mostra.
        #[arg(long)]
        apply: bool,
    },
    /// Troca a raiz de uma fonte (ex.: mudou a letra da unidade) e revalida as faixas.
    RemapSource {
        file: PathBuf,
        /// Número da fonte (veja `djpro sources`) ou a raiz atual.
        source: String,
        new_root: PathBuf,
        /// Grava a troca. Sem isso, só mostra o que aconteceria.
        #[arg(long)]
        apply: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    init_tracing(cli.verbose);
    match cli.command {
        Command::Init {
            file,
            name,
            sources,
        } => {
            let name = name.unwrap_or_else(|| {
                file.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            let mut ws = Workspace::create(&file, name)
                .with_context(|| format!("criando {}", file.display()))?;
            for s in sources {
                let abs = std::path::absolute(&s).unwrap_or(s);
                ws.add_source(abs);
            }
            ws.save()?;
            djpro_db::open(&ws.cache_dir()).context("criando o banco da área de trabalho")?;
            out(&format!("Área de trabalho criada: {}", ws.file().display()));
        }
        Command::Info { file } => {
            let ws = Workspace::open(&file)?;
            out(&describe(&ws));
        }
        Command::Modules => {
            for m in djpro_modules::Registry::with_builtins().iter() {
                let man = m.manifest();
                out(&format!("módulo  {:<18} v{}", man.id, man.version));
            }
            for s in djpro_integrations::all() {
                let i = s.info();
                out(&format!("integra {:<18} {:?}", i.id, i.status));
            }
        }
        Command::Scan { file } => scan(&file)?,
        Command::Bpm { file, min, max } => bpm(&file, min, max)?,
        Command::Key { file } => key(&file)?,
        Command::Energy { file } => energy(&file)?,
        Command::PendrivePreview { file, pendrive } => pendrive_preview(&file, &pendrive)?,
        Command::Sources { file } => sources(&file)?,
        Command::ExportManifest { file, out } => export_manifest(&file, &out)?,
        Command::ImportManifest {
            file,
            manifest,
            overwrite,
            apply,
        } => import_manifest(&file, &manifest, overwrite, apply)?,
        Command::Relink { file, roots, apply } => relink(&file, &roots, apply)?,
        Command::RemapSource {
            file,
            source,
            new_root,
            apply,
        } => remap_source(&file, &source, &new_root, apply)?,
    }
    Ok(())
}

/// Progresso na saída de erro, sobrescrevendo a mesma linha.
struct StderrProgress;

impl ProgressSink for StderrProgress {
    #[allow(clippy::print_stderr)]
    fn report(&self, p: JobProgress) {
        match p.total {
            Some(t) => eprint!("\r{:<22} {}/{}   ", p.stage_key, p.done, t),
            None => eprint!("\r{:<22} {}   ", p.stage_key, p.done),
        }
    }
}

fn scan(file: &std::path::Path) -> Result<()> {
    let ws = Workspace::open(file)?;
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    let r = djpro_scan::scan_workspace(&ws, &mut conn, &StderrProgress, &CancelToken::default())?;
    let s = djpro_db::library::stats(&conn)?;
    out("");
    out(&format!(
        "Encontradas {} · novas/alteradas {} · sem mudança {} · ausentes {} · ilegíveis {} ({} ms)",
        r.found, r.new_or_changed, r.unchanged, r.missing, r.unreadable, r.elapsed_ms
    ));
    for p in &r.unreachable_sources {
        out(&format!("Pasta inacessível: {}", p.display()));
    }
    let formats: Vec<String> = s
        .by_format
        .iter()
        .map(|(f, n)| format!("{f} {n}"))
        .collect();
    out(&format!(
        "Biblioteca: {} faixas · {}",
        s.total,
        formats.join(" · ")
    ));
    out(&format!(
        "Sem artista {} · sem gênero {} · sem BPM {} · possíveis duplicatas {}",
        s.missing_artist, s.missing_genre, s.missing_bpm, s.possible_duplicates
    ));
    Ok(())
}

fn bpm(file: &std::path::Path, min: f64, max: f64) -> Result<()> {
    let mut pcm: Vec<f32> = Vec::new();
    let rate = djpro_audio::decode_mono(file, |s, _| pcm.extend_from_slice(s))
        .with_context(|| format!("decodificando {}", file.display()))?;
    let cfg = djpro_analysis::bpm::BpmConfig {
        min_bpm: min,
        max_bpm: max,
    };
    let r = djpro_analysis::bpm::analyze(&pcm, rate, &cfg)?;
    out(&format!(
        "{:.2} BPM · confiança {:.0}% · tempo 1 em {:.0} ms · frase em {}",
        r.bpm,
        r.confidence * 100.0,
        r.first_beat_ms,
        r.phrase_start_ms
            .map_or("—".into(), |p| format!("{p:.0} ms"))
    ));
    Ok(())
}

fn key(file: &std::path::Path) -> Result<()> {
    let mut pcm: Vec<f32> = Vec::new();
    let rate = djpro_audio::decode_mono(file, |s, _| pcm.extend_from_slice(s))
        .with_context(|| format!("decodificando {}", file.display()))?;
    let r = djpro_analysis::key::analyze(&pcm, rate)?;
    let alts: Vec<String> = r
        .alternatives
        .iter()
        .map(|(k, c)| format!("{k} ({:.0}%)", c * 100.0))
        .collect();
    out(&format!(
        "{} ({}) · confiança {:.0}% · alternativas: {}",
        r.key,
        r.key.musical(),
        r.confidence * 100.0,
        alts.join(", ")
    ));
    Ok(())
}

fn energy(file: &std::path::Path) -> Result<()> {
    let mut meter: Option<djpro_analysis::loudness::LoudnessMeter> = None;
    djpro_audio::decode_interleaved(file, |s, channels, rate| {
        meter
            .get_or_insert_with(|| djpro_analysis::loudness::LoudnessMeter::new(rate, channels))
            .push(s);
    })
    .with_context(|| format!("decodificando {}", file.display()))?;
    let l = meter
        .and_then(djpro_analysis::loudness::LoudnessMeter::finish)
        .context("áudio curto demais")?;
    let e = djpro_analysis::energy::analyze(&l);
    out(&format!(
        "{:.1} LUFS · pico {:.1} dBFS · energia {} · drop {}",
        l.integrated,
        l.peak_db,
        e.as_ref().map_or("—".into(), |e| format!(
            "{} (volume {:.2}, pegada {:.2}, fôlego {:.2})",
            e.level, e.loudness, e.punch, e.sustain
        )),
        e.and_then(|e| e.drop_ms.map(|d| format!(
            "{}:{:02}{}",
            d / 60_000,
            (d / 1000) % 60,
            if e.clear_drop {
                ""
            } else {
                " (sem salto claro)"
            }
        )))
        .unwrap_or_else(|| "—".into())
    ));
    Ok(())
}

fn export_manifest(file: &std::path::Path, dest: &std::path::Path) -> Result<()> {
    let ws = Workspace::open(file)?;
    let conn = djpro_db::open(&ws.cache_dir())?;
    let now = jiff::Timestamp::now().as_second();
    let (m, report) = djpro_db::manifest::export(&conn, now)?;
    std::fs::write(dest, djpro_db::manifest::to_json(&m)?)?;
    out(&format!(
        "{} faixas exportadas · {} sem assinatura (ficaram de fora)",
        report.exported, report.without_signature
    ));
    Ok(())
}

fn import_manifest(
    file: &std::path::Path,
    manifest: &std::path::Path,
    overwrite: bool,
    apply: bool,
) -> Result<()> {
    use djpro_db::manifest::{Level, Options, apply as apply_work, collect, match_entries, parse};
    let ws = Workspace::open(file)?;
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    let m = parse(&std::fs::read_to_string(manifest)?)?;
    let matches = match_entries(&conn, &m, &djpro_analysis::signature::coverage)?;
    let count = |l: Level| matches.iter().filter(|x| x.level == l).count();
    out(&format!(
        "{} no manifesto · casadas: {} pelo áudio, {} pelo arquivo, {} pela fingerprint",
        m.tracks.len(),
        count(Level::AudioHash),
        count(Level::FileHash),
        count(Level::Fingerprint)
    ));
    let work = collect(&conn, &m, &matches, Options { overwrite })?;
    let p = work.preview();
    out(&format!(
        "{} faixas mudariam · {} campos · {} cues · {} beatgrids · {} sugestões",
        p.tracks_changed, p.fields, p.cues, p.beatgrids, p.suggestions
    ));
    if apply {
        apply_work(&mut conn, &work, jiff::Timestamp::now().as_second())?;
        out("Importado (desfazível pelo histórico).");
    } else {
        out("Nada foi gravado. Use --apply para importar.");
    }
    Ok(())
}

/// Cues do pendrive como cues a importar: só hot cue A a H (os outros oito não cabem) e memória.
fn new_cues_of(cues: &[djpro_pendrive::cues::Cue]) -> Vec<djpro_db::cues::NewCue> {
    cues.iter()
        .filter(|c| c.slot <= 8)
        .map(|c| djpro_db::cues::NewCue {
            slot: c.slot.checked_sub(1),
            position_ms: i64::from(c.start_ms),
            length_ms: c.end_ms.map(|e| i64::from(e) - i64::from(c.start_ms)),
            label: Some(c.comment.clone()).filter(|l| !l.is_empty()),
            color: None,
        })
        .collect()
}

fn pendrive_preview(file: &std::path::Path, root: &std::path::Path) -> Result<()> {
    use djpro_pendrive::import_preview::{Candidate, Match, MatchBy, classify, file_name_of};

    let source = djpro_pendrive_guard::open_readonly(root)
        .map_err(|e| anyhow::anyhow!("não abri o pendrive ({}): {e}", e.code()))?;
    let lib = djpro_pendrive::reader::read_library(&mut |p| {
        source
            .read(p)
            .map_err(|e| std::io::Error::other(e.to_string()))
    })?;
    let ws = Workspace::open(file)?;
    let conn = djpro_db::open(&ws.cache_dir())?;
    let files = djpro_db::export::library_files(&conn)?;
    let candidates: Vec<Candidate> = files
        .iter()
        .filter_map(|f| {
            Some(Candidate {
                id: f.id.0,
                file_name: file_name_of(&f.rel_path),
                file_size: f.file_size?,
                quick_hash: f.quick_hash.clone(),
            })
        })
        .collect();

    let (mut existing, mut new, mut no_audio) = (0, 0, 0);
    let (mut with_new_cues, mut new_cues, mut with_grid, mut warned) = (0, 0, 0, 0);
    let mut examples = Vec::new();
    for t in &lib.tracks {
        let m = &t.meta;
        if t.grid.is_some() {
            with_grid += 1;
        }
        if !t.warnings.is_empty() {
            warned += 1;
        }
        let resolved = source.resolve(&m.file_path).ok();
        let size = resolved
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|md| md.len());
        let kind = classify(
            &m.file_path,
            size,
            || {
                resolved
                    .as_ref()
                    .and_then(|p| djpro_scan::quick_hash(p).ok())
            },
            &candidates,
        );
        match kind {
            Match::NoAudio => no_audio += 1,
            Match::New => new += 1,
            Match::Existing { id, by } => {
                existing += 1;
                // Só os cues que ainda não existem na faixa (hot cue A a H; o resto não cabe).
                let incoming = new_cues_of(&m.cues);
                let fresh =
                    djpro_db::cues::missing(&conn, djpro_core::ids::TrackId(id), &incoming)?;
                if !fresh.is_empty() {
                    with_new_cues += 1;
                    new_cues += fresh.len();
                }
                if examples.len() < 5 {
                    let how = match by {
                        MatchBy::QuickHash => "hash",
                        MatchBy::NameSize => "nome+tamanho",
                    };
                    examples.push(format!(
                        "  {} — {} → faixa {id} ({how}), {} cues novos",
                        m.artist,
                        m.title,
                        fresh.len()
                    ));
                }
            }
        }
    }
    out(&format!(
        "Pendrive: {} faixas · {} playlists/pastas · banco {:?}",
        lib.tracks.len(),
        lib.library.playlists.len(),
        lib.source
    ));
    out(&format!(
        "Já estão na biblioteca {existing} · novas {new} · sem áudio no pendrive {no_audio}"
    ));
    out(&format!(
        "Com grade {with_grid} · com aviso na análise {warned} · {new_cues} cues novos em {with_new_cues} faixas já existentes"
    ));
    for e in examples {
        out(&e);
    }
    out("Nada foi gravado (prévia).");
    Ok(())
}

fn sources(file: &std::path::Path) -> Result<()> {
    let ws = Workspace::open(file)?;
    let conn = djpro_db::open(&ws.cache_dir())?;
    for (id, root) in djpro_db::relocate::source_roots(&conn)? {
        out(&format!("{id:>3}  {root}"));
    }
    Ok(())
}

fn relink(file: &std::path::Path, roots: &[PathBuf], apply: bool) -> Result<()> {
    use djpro_scan::relocate::{Found, MatchLevel, locate};
    let ws = Workspace::open(file)?;
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    let missing = djpro_db::relocate::missing_tracks(&conn, None)?.len();
    // Caminhos absolutos: as fontes são guardadas assim e a comparação é por prefixo.
    let roots: Vec<PathBuf> = roots
        .iter()
        .map(|r| std::path::absolute(r).unwrap_or_else(|_| r.clone()))
        .collect();
    let found = locate(&conn, None, &roots, &CancelToken::default())?;
    out(&format!(
        "{missing} faixas ausentes · {} candidatos",
        found.len()
    ));
    let level = |l: MatchLevel| match l {
        MatchLevel::RelPath => "caminho",
        MatchLevel::NameSize => "nome+tamanho",
        MatchLevel::QuickHash => "hash rápido",
        MatchLevel::FileHash => "hash completo",
    };
    for f in &found {
        out(&format!(
            "  faixa {:<6} {:<14} {:>3.0}%{}  {}",
            f.track.0,
            level(f.level),
            f.confidence * 100.0,
            if f.ambiguous { " (ambíguo)" } else { "" },
            f.path.display()
        ));
    }
    if apply {
        let exact: Vec<(djpro_core::ids::TrackId, PathBuf)> = found
            .iter()
            .filter(|f: &&Found| f.is_exact())
            .map(|f| (f.track, f.path.clone()))
            .collect();
        let (action, skipped) = djpro_db::relocate::relink(
            &mut conn,
            &exact,
            &djpro_core::history::Origin::User,
            jiff::Timestamp::now().as_second(),
        )?;
        out(&format!(
            "Religadas: {} · não aplicadas: {}",
            action.map_or(0, |a| a.tracks.len()),
            skipped.len() + found.len() - exact.len()
        ));
    } else if found.iter().any(Found::is_exact) {
        out("Use --apply para religar as correspondências exatas.");
    }
    Ok(())
}

fn remap_source(
    file: &std::path::Path,
    source: &str,
    new_root: &std::path::Path,
    apply: bool,
) -> Result<()> {
    let ws = Workspace::open(file)?;
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    let roots = djpro_db::relocate::source_roots(&conn)?;
    let id = source
        .parse::<i64>()
        .ok()
        .or_else(|| {
            let want = source.replace('\\', "/").to_lowercase();
            roots
                .iter()
                .find(|(_, r)| r.replace('\\', "/").to_lowercase() == want)
                .map(|(i, _)| *i)
        })
        .with_context(|| format!("fonte não encontrada: {source}"))?;
    let new_root = std::path::absolute(new_root)?;
    let (reval, report) = djpro_scan::relocate::revalidate(&conn, id, &new_root)?;
    out(&format!(
        "Fonte {id} → {}: {} iguais · {} ausentes · {} com conteúdo diferente",
        new_root.display(),
        report.found,
        report.missing,
        report.mismatched
    ));
    if apply {
        let root = new_root.to_string_lossy().replace('\\', "/");
        djpro_db::relocate::remap_root(
            &mut conn,
            id,
            &root,
            &reval,
            &djpro_core::history::Origin::User,
            jiff::Timestamp::now().as_second(),
        )?;
        out("Raiz trocada e registrada no histórico (dá para desfazer).");
    } else {
        out("Use --apply para gravar a troca.");
    }
    Ok(())
}

fn describe(ws: &Workspace) -> String {
    format!("# {}\n{:#?}", ws.file().display(), ws.config)
}

#[allow(clippy::print_stdout)]
fn out(s: &str) {
    println!("{s}");
}

fn init_tracing(verbose: u8) {
    let level = match verbose {
        0 => "warn",
        1 => "info",
        _ => "debug",
    };
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
}
