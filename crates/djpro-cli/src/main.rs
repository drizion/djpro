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
