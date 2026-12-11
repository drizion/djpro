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
    /// Pro DJ Link, só escuta (não envia nada): lista os aparelhos e registra o que tocou.
    /// Experimental, ainda não validado em aparelho (`docs/PRO_DJ_LINK.md`).
    ProlinkListen {
        /// Duração da escuta, em segundos.
        #[arg(long, default_value_t = 3600)]
        seconds: u64,
        /// Arquivo de saída (uma faixa tocada por linha, JSON). Gravado a cada faixa que termina.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Segundos de som para a faixa contar como tocada.
        #[arg(long, default_value_t = 30)]
        min_audible: u64,
        /// Mostra os decks ao vivo (faixa, BPM, posição), uma vez por segundo quando algo muda.
        #[arg(long)]
        live: bool,
    },
    /// Pro DJ Link, fase 4: monta o comando Load Settings (opções de player) a partir de um perfil
    /// JSON e mostra o pacote. **Por padrão não envia nada.** Para enviar é preciso `--enviar` e
    /// `--confirmo <player>` igual ao `--player`. Experimental, NÃO validado em aparelho
    /// (`docs/PRO_DJ_LINK_LOAD_SETTINGS.md`).
    ProlinkLoadSettings {
        /// Perfil JSON com todas as opções (nome -> índice da escolha).
        perfil: PathBuf,
        /// Player que recebe (1 a 6).
        #[arg(long)]
        player: u8,
        /// IP do player (só para enviar).
        #[arg(long)]
        ip: Option<std::net::Ipv4Addr>,
        /// Número que o DJPro usa como remetente (não pode ser de um aparelho que já existe).
        #[arg(long = "como", default_value_t = 5)]
        como: u8,
        /// Players já vistos na rede (separados por vírgula).
        #[arg(long, value_delimiter = ',')]
        ocupados: Vec<u8>,
        /// Liga o envio de verdade.
        #[arg(long)]
        enviar: bool,
        /// Confirma o player de destino (deve ser igual a `--player`).
        #[arg(long)]
        confirmo: Option<u8>,
    },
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
    /// Cria um pacote portátil `.djpropack` (spec §7.10) com as análises, playlists e
    /// configuração. Com `--com-musicas`, leva também as músicas. Nunca sobrescreve um pacote.
    PackageExport {
        file: PathBuf,
        out: PathBuf,
        /// Variante completa: inclui os arquivos de música.
        #[arg(long)]
        com_musicas: bool,
    },
    /// Mostra o que há num pacote (sem alterar nada): variante, faixas, músicas e tamanho.
    PackageInfo { pacote: PathBuf },
    /// Abre um pacote num computador novo: cria a área de trabalho, traz as músicas (variante
    /// completa) para `--musicas`, escaneia e aplica análises e playlists. Nunca sobrescreve.
    PackageImport {
        pacote: PathBuf,
        /// Área de trabalho (.djpro) a criar.
        #[arg(long)]
        into: PathBuf,
        /// Pasta das músicas: destino da extração (completo) ou onde elas já estão (só análises).
        #[arg(long)]
        musicas: PathBuf,
    },
    /// Lê um pendrive do Rekordbox (somente leitura, experimental, spec §14.2.9) e mostra o que a
    /// importação traria para a biblioteca. Com --apply, grava na biblioteca do DJPro (nunca no
    /// pendrive), com histórico.
    PendriveImport {
        file: PathBuf,
        /// Raiz do pendrive (a pasta que tem `PIONEER` e `Contents`).
        pendrive: PathBuf,
        /// Troca também valores diferentes (padrão: só preenche o que está vazio).
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        apply: bool,
        /// Com --apply, copia também o áudio das faixas novas para a pasta de músicas da
        /// biblioteca (`Rekordbox - <pendrive>/`) e importa tudo. Nunca sobrescreve.
        #[arg(long)]
        copy_new: bool,
    },
    /// Pro DJ Link, fase 3: liga o que tocou (`prolink-listen --out`) à biblioteca pelo pendrive
    /// e mostra o set. Com --apply, cria a playlist `Sets/<nome>` na biblioteca (com histórico,
    /// desfaz com Ctrl+Z). Não escreve no pendrive. Experimental, não validado em aparelho.
    ProlinkSet {
        file: PathBuf,
        /// Arquivo gravado por `prolink-listen --out`.
        played: PathBuf,
        /// Raiz do pendrive de onde as faixas foram carregadas.
        #[arg(long)]
        pendrive: PathBuf,
        /// Nome da playlist (padrão: `Set AAAA-MM-DD HH:MM (UTC)`).
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// Confere os arquivos de configuração do aparelho (`MYSETTING.DAT`, `MYSETTING2.DAT`,
    /// `DJMMYSETTING.DAT`, `DEVSETTING.DAT`) de uma exportação. Só lê: mostra o que passou
    /// (cabeçalho, tamanho e CRC) e recusa o conjunto se um arquivo falhar.
    DeviceSettings {
        /// Raiz do pendrive (com `PIONEER/`) ou a própria pasta `PIONEER`.
        pasta: PathBuf,
        /// Mostra cada opção (posição e valor). Os nomes ainda não são conhecidos.
        #[arg(long)]
        mostrar: bool,
    },
    /// Valida um pendrive de forma estrita (somente leitura, spec §14.2.8): lê a biblioteca
    /// como um aparelho leria e aponta cada divergência (arquivo, campo, esperado × encontrado).
    /// Sai com erro se houver algum erro estrutural (avisos não reprovam).
    PendriveValidate {
        /// Raiz do pendrive (a pasta que tem `PIONEER` e `Contents`).
        pendrive: PathBuf,
        /// Raiz de um pendrive de controle exportado pelo Rekordbox com as mesmas faixas.
        #[arg(long)]
        controle: Option<PathBuf>,
        /// Mostra todas as divergências (padrão: até 50 por gravidade).
        #[arg(long)]
        tudo: bool,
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

#[allow(clippy::too_many_lines)] // um braço por subcomando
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
        Command::ProlinkListen {
            seconds,
            out: out_file,
            min_audible,
            live,
        } => prolink_listen(seconds, out_file.as_deref(), min_audible, live)?,
        Command::ProlinkLoadSettings {
            perfil,
            player,
            ip,
            como,
            ocupados,
            enviar,
            confirmo,
        } => prolink_load_settings(&perfil, player, ip, como, &ocupados, enviar, confirmo)?,
        Command::Energy { file } => energy(&file)?,
        Command::ProlinkSet {
            file,
            played,
            pendrive,
            name,
            apply,
        } => prolink_set(&file, &played, &pendrive, name.as_deref(), apply)?,
        Command::PendriveImport {
            file,
            pendrive,
            overwrite,
            apply,
            copy_new,
        } => pendrive_import(&file, &pendrive, overwrite, apply, copy_new)?,
        Command::DeviceSettings { pasta, mostrar } => device_settings(&pasta, mostrar)?,
        Command::PendriveValidate {
            pendrive,
            controle,
            tudo,
        } => pendrive_validate(&pendrive, controle.as_deref(), tudo)?,
        Command::Sources { file } => sources(&file)?,
        Command::ExportManifest { file, out } => export_manifest(&file, &out)?,
        Command::ImportManifest {
            file,
            manifest,
            overwrite,
            apply,
        } => import_manifest(&file, &manifest, overwrite, apply)?,
        Command::PackageExport {
            file,
            out,
            com_musicas,
        } => package_export(&file, &out, com_musicas)?,
        Command::PackageInfo { pacote } => package_info(&pacote)?,
        Command::PackageImport {
            pacote,
            into,
            musicas,
        } => package_import(&pacote, &into, &musicas)?,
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

fn prolink_listen(
    seconds: u64,
    out_file: Option<&std::path::Path>,
    min_audible: u64,
    live: bool,
) -> Result<()> {
    use djpro_prolink::{LiveState, Packet, SetRecorder, listener::Listener};
    use std::io::Write;
    use std::time::{Duration, Instant};

    let listener = Listener::open()?;
    let mut file = out_file
        .map(|p| std::fs::File::create(p).with_context(|| format!("criando {}", p.display())))
        .transpose()?;
    let mut rec = SetRecorder::new(min_audible * 1000);
    let mut seen = std::collections::HashSet::new();
    let mut state = LiveState::new();
    let mut dirty = false;
    let mut last_print = 0u64;
    let start = Instant::now();
    out("Escutando a rede dos players (somente leitura, nada é enviado)…");
    let mut emit = |t: &djpro_prolink::PlayedTrack| -> Result<()> {
        out(&format!(
            "tocou: player {} · faixa {} · {} s com som",
            t.player,
            t.rekordbox_id,
            t.audible_ms / 1000
        ));
        if let Some(f) = file.as_mut() {
            writeln!(f, "{}", serde_json::to_string(t)?)?;
            f.flush()?;
        }
        Ok(())
    };
    while start.elapsed() < Duration::from_secs(seconds) {
        let now_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        for r in listener.poll() {
            dirty |= state.apply(now_ms, &r.packet);
            match r.packet {
                Packet::Announce(a) if seen.insert((a.player, a.ip)) => {
                    out(&format!(
                        "aparelho: {} (player {}) em {}",
                        a.name, a.player, a.ip
                    ));
                }
                Packet::Status(st) => {
                    if let Some(done) = rec.feed(now_ms, &st) {
                        emit(&done)?;
                    }
                }
                _ => {}
            }
        }
        if live && dirty && now_ms.saturating_sub(last_print) >= 1000 {
            dirty = false;
            last_print = now_ms;
            for d in state.decks() {
                out(&live_line(d, now_ms));
            }
        }
    }
    for t in &rec.close_all() {
        emit(t)?;
    }
    Ok(())
}

fn prolink_set(
    file: &std::path::Path,
    played_file: &std::path::Path,
    root: &std::path::Path,
    name: Option<&str>,
    apply: bool,
) -> Result<()> {
    use djpro_pendrive::import_preview::Match;
    use djpro_prolink::{Resolved, build_set, library_ids, parse_jsonl};

    let text = std::fs::read_to_string(played_file)
        .with_context(|| format!("lendo {}", played_file.display()))?;
    let played =
        parse_jsonl(&text).map_err(|e| anyhow::anyhow!("{}: {e}", played_file.display()))?;
    let source = djpro_pendrive_guard::open_readonly(root)
        .map_err(|e| anyhow::anyhow!("não abri o pendrive ({}): {e}", e.code()))?;
    let ws = Workspace::open(file)?;
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    let plan = djpro_device_import::build_plan(&conn, &source, false)
        .map_err(|e| anyhow::anyhow!("{} ({})", e, e.code()))?;

    // Só as faixas carregadas de um pendrive/SD (slot 2 ou 3) e analisadas podem ser ligadas
    // ao pendrive informado; o resto fica no set sem título.
    let set = build_set(&played, |p| {
        if !matches!(p.slot, 2 | 3) || p.track_type != 1 {
            return None;
        }
        let t = plan.tracks.iter().find(|t| t.device_id == p.rekordbox_id)?;
        let library_id = match t.kind {
            Match::Existing { id, .. } => Some(id),
            _ => None,
        };
        Some(Resolved {
            title: t.title.clone(),
            artist: t.artist.clone(),
            library_id,
        })
    });
    for e in &set {
        out(&format!(
            "{:>2}. {} — {} · {} s com som · P{}{}",
            e.order,
            e.artist.as_deref().unwrap_or("?"),
            e.title.as_deref().unwrap_or("(faixa desconhecida)"),
            e.played.audible_ms / 1000,
            e.played.player,
            if e.library_id.is_some() {
                ""
            } else {
                " · fora da biblioteca"
            }
        ));
    }
    let ids = library_ids(&set);
    out(&format!(
        "{} faixas tocadas · {} ligadas à biblioteca",
        set.len(),
        ids.len()
    ));
    if !apply {
        out("Nada foi gravado (prévia). Use --apply para criar a playlist.");
        return Ok(());
    }
    if ids.is_empty() {
        out("Nenhuma faixa ligada à biblioteca: playlist não criada.");
        return Ok(());
    }
    let now = jiff::Timestamp::now().as_second();
    let list = djpro_db::manual_playlists::list(&conn)?;
    let folder = match list
        .iter()
        .find(|p| p.is_folder && p.parent_id.is_none() && p.name == "Sets")
    {
        Some(f) => f.id,
        None => djpro_db::manual_playlists::create(&mut conn, "Sets", None, true, now)?.0,
    };
    let title = name.map_or_else(
        || {
            jiff::Timestamp::now()
                .strftime("Set %Y-%m-%d %H:%M (UTC)")
                .to_string()
        },
        str::to_owned,
    );
    let (id, _) = djpro_db::manual_playlists::create(&mut conn, &title, Some(folder), false, now)?;
    djpro_db::manual_playlists::add_tracks(&mut conn, id, &ids, now)?;
    out(&format!(
        "Playlist \"Sets/{title}\" criada com {} faixas.",
        ids.len()
    ));
    Ok(())
}

fn live_line(d: &djpro_prolink::Deck, now_ms: u64) -> String {
    let mm_ss = |ms: u32| format!("{:02}:{:02}", ms / 60_000, ms / 1000 % 60);
    let track = d.track.map_or_else(
        || "sem faixa".to_owned(),
        |t| format!("faixa {} (de P{})", t.rekordbox_id, t.source_player),
    );
    let bpm = d.bpm.map_or_else(
        || "- BPM".to_owned(),
        |b| format!("{b:.1} BPM ({:+.1}%)", d.pitch_percent),
    );
    let pos = d.position_ms(now_ms).map_or_else(String::new, |p| {
        let len = d
            .length_s
            .map_or_else(String::new, |l| format!(" / {}", mm_ss(l * 1000)));
        format!(" · {}{len}", mm_ss(p))
    });
    let flags: String = [
        (d.master, " master"),
        (d.sync, " sync"),
        (d.on_air, " no ar"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, t)| *t)
    .collect();
    let off = if d.online(now_ms) { "" } else { " [offline]" };
    format!(
        "P{} {} · {track} · {:?} · {bpm}{pos}{flags}{off}",
        d.player, d.name, d.state
    )
}

fn prolink_load_settings(
    perfil: &std::path::Path,
    player: u8,
    ip: Option<std::net::Ipv4Addr>,
    como: u8,
    ocupados: &[u8],
    enviar: bool,
    confirmo: Option<u8>,
) -> Result<()> {
    use djpro_prolink_settings::{PlayerSettings, SendPolicy, build, send};

    let text =
        std::fs::read_to_string(perfil).with_context(|| format!("lendo {}", perfil.display()))?;
    let settings =
        PlayerSettings::from_json(&text).map_err(|e| anyhow::anyhow!("{e} ({})", e.code()))?;
    let packet = build(&settings, como, player, ocupados)
        .map_err(|e| anyhow::anyhow!("{e} ({})", e.code()))?;
    let hex = packet.iter().fold(String::new(), |mut acc, b| {
        use std::fmt::Write;
        let _ = write!(acc, "{b:02x}");
        acc
    });
    out(&format!(
        "Pacote Load Settings ({} bytes) para o player {player}:\n{hex}",
        packet.len()
    ));
    if !enviar {
        out("Nada foi enviado (prévia). Para enviar: --enviar --confirmo <player> --ip <IP>.");
        return Ok(());
    }
    let ip = ip.context("faltou --ip para enviar")?;
    let policy = SendPolicy {
        enabled: true,
        confirmed_player: confirmo,
    };
    send(policy, &settings, como, player, ip, ocupados)
        .map_err(|e| anyhow::anyhow!("{e} ({})", e.code()))?;
    out(&format!(
        "Enviado ao player {player} em {ip}. Confira o display do aparelho."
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

fn mib(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let m = bytes as f64 / 1_048_576.0;
    format!("{m:.1} MiB")
}

fn show_header(h: &djpro_package::Header) {
    out(&format!(
        "Pacote de “{}” · {} faixas com análises · {} playlists",
        h.workspace_name, h.tracks, h.playlists
    ));
    match h.variant {
        djpro_package::Variant::Full => out(&format!(
            "Músicas INCLUÍDAS: {} arquivos, {}",
            h.audio.len(),
            mib(h.audio_bytes())
        )),
        djpro_package::Variant::Analyses => {
            out(
                "Músicas NÃO incluídas: só as análises (as músicas precisam estar no computador novo)",
            );
        }
    }
    for s in &h.sources {
        out(&format!("  pasta {} · {} faixas", s.name, s.tracks));
    }
    if h.without_signature > 0 {
        out(&format!(
            "{} faixas sem assinatura: {}",
            h.without_signature,
            if h.variant == djpro_package::Variant::Full {
                "foram levadas com as músicas e só serão reconhecidas pelo arquivo"
            } else {
                "ficaram de fora (rode a análise de áudio e exporte de novo)"
            }
        ));
    }
    for f in &h.audio_failed {
        out(&format!("Música não lida (ficou fora do pacote): {f}"));
    }
}

fn package_export(file: &std::path::Path, dest: &std::path::Path, with_audio: bool) -> Result<()> {
    use djpro_package::{ExportOptions, Variant};
    let ws = Workspace::open(file)?;
    let conn = djpro_db::open(&ws.cache_dir())?;
    let h = djpro_package::export(
        &conn,
        &ws.config,
        dest,
        &ExportOptions {
            variant: if with_audio {
                Variant::Full
            } else {
                Variant::Analyses
            },
            now: jiff::Timestamp::now().as_second(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        &CancelToken::default(),
        &StderrProgress,
    )?;
    out("");
    show_header(&h);
    out(&format!("Gravado em {}", dest.display()));
    Ok(())
}

fn package_info(pack: &std::path::Path) -> Result<()> {
    show_header(&djpro_package::Package::open(pack)?.header);
    Ok(())
}

fn package_import(
    pack: &std::path::Path,
    into: &std::path::Path,
    music: &std::path::Path,
) -> Result<()> {
    let pkg = djpro_package::Package::open(pack)?;
    show_header(&pkg.header);
    let mut ws = Workspace::create(into, pkg.header.workspace_name.clone())?;
    let cfg = pkg.config()?;
    ws.config.conversion = cfg.conversion;
    ws.config.genres = cfg.genres;
    ws.config.modules = cfg.modules;
    ws.config.workspace.locale = cfg.workspace.locale;
    ws.config.workspace.theme = cfg.workspace.theme;
    let full = pkg.header.variant == djpro_package::Variant::Full;
    if full {
        let r =
            djpro_package::extract_audio(&pkg, music, &CancelToken::default(), &StderrProgress)?;
        out("");
        out(&format!(
            "Músicas: {} copiadas ({}) · {} já estavam lá · {} com nome diferente por conflito",
            r.written,
            mib(r.bytes),
            r.reused,
            r.renamed
        ));
    }
    ws.add_source(music);
    ws.save()?;
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    djpro_scan::scan_workspace(&ws, &mut conn, &StderrProgress, &CancelToken::default())?;
    let placed = djpro_package::locate_placed(&pkg, music);
    let now = jiff::Timestamp::now().as_second();
    let a = djpro_package::apply(
        &mut conn,
        &pkg,
        &placed,
        &djpro_analysis::signature::coverage,
        false,
        now,
    )?;
    out("");
    out(&format!(
        "Análises aplicadas · playlists criadas {} (reaproveitadas {}) · faixas sem par {}",
        a.playlists.created, a.playlists.reused, a.unmatched
    ));
    if !full && a.unmatched > 0 {
        out(
            "As faixas só são reconhecidas depois de analisadas neste computador (assinatura): analise o áudio no app e importe de novo as análises.",
        );
    }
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

fn device_settings(pasta: &std::path::Path, mostrar: bool) -> Result<()> {
    use djpro_pendrive::settings::{DeviceSettings, SettingsKind};
    let base = std::fs::read_dir(pasta)?
        .filter_map(Result::ok)
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("PIONEER")
        })
        .map_or_else(|| pasta.to_path_buf(), |e| e.path());
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&base)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if SettingsKind::from_file_name(&name).is_some() {
            files.push((name, std::fs::read(entry.path())?));
        }
    }
    let set = DeviceSettings::from_files(files)
        .map_err(|e| anyhow::anyhow!("conjunto recusado ({}): {e}", e.code()))?;
    for f in set.files() {
        out(&format!(
            "OK {} ({} bytes, CRC conferido)",
            f.kind().file_name(),
            f.bytes().len()
        ));
    }
    if mostrar {
        for f in set.files() {
            out(&format!("{}:", f.kind().file_name()));
            for o in f.options() {
                let aviso = match o.state {
                    djpro_pendrive::settings::OptionState::Known => "",
                    djpro_pendrive::settings::OptionState::Unknown => "  (posição ainda sem nome)",
                    djpro_pendrive::settings::OptionState::Odd => {
                        "  (valor fora do padrão, sem nome)"
                    }
                };
                out(&format!("  [{:>2}] {:#04x}{aviso}", o.offset, o.value));
            }
        }
    }
    for k in set.missing() {
        out(&format!("ausente: {}", k.file_name()));
    }
    Ok(())
}

/// Pendrive aberto só para leitura, visto como o `Volume` do validador.
struct ReadOnlyVolume(djpro_pendrive_guard::RekordboxSource);

impl djpro_pendrive::validate::Volume for ReadOnlyVolume {
    fn read(&mut self, path: &str) -> std::io::Result<Vec<u8>> {
        self.0.read(path).map_err(|e| match e {
            djpro_pendrive_guard::ReadOnlyError::Io(io) => io,
            other => std::io::Error::other(other.to_string()),
        })
    }

    fn size(&mut self, path: &str) -> Option<u64> {
        let full = self.0.resolve(path).ok()?;
        std::fs::metadata(full).ok().map(|m| m.len())
    }
}

fn pendrive_validate(
    root: &std::path::Path,
    control: Option<&std::path::Path>,
    all: bool,
) -> Result<()> {
    let open = |p: &std::path::Path| {
        djpro_pendrive_guard::open_readonly(p)
            .map(ReadOnlyVolume)
            .map_err(|e| anyhow::anyhow!("não abri {} ({}): {e}", p.display(), e.code()))
    };
    let mut vol = open(root)?;
    let mut ctrl = control.map(open).transpose()?;
    let report = djpro_pendrive::validate::validate(
        &mut vol,
        ctrl.as_mut()
            .map(|c| c as &mut dyn djpro_pendrive::validate::Volume),
    );
    out(&report.render(if all { None } else { Some(50) }));
    if report.is_ok() {
        Ok(())
    } else {
        anyhow::bail!("o pendrive tem {} erro(s) estrutural(is)", report.errors())
    }
}

fn pendrive_import(
    file: &std::path::Path,
    root: &std::path::Path,
    overwrite: bool,
    apply: bool,
    copy_new: bool,
) -> Result<()> {
    let source = djpro_pendrive_guard::open_readonly(root)
        .map_err(|e| anyhow::anyhow!("não abri o pendrive ({}): {e}", e.code()))?;
    let ws = Workspace::open(file)?;
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    let mut plan = djpro_device_import::build_plan(&conn, &source, overwrite)
        .map_err(|e| anyhow::anyhow!("{} ({})", e, e.code()))?;
    let s = plan.summary();
    out(&format!(
        "Pendrive \"{}\": {} faixas · {} playlists · banco {:?}",
        plan.device_name, s.tracks, s.playlists, plan.source
    ));
    out(&format!(
        "Já estão na biblioteca {} · novas {} ({} MB de áudio; entram com --copy-new) · sem áudio no pendrive {}",
        s.existing,
        s.new,
        s.new_bytes / 1_000_000,
        s.no_audio
    ));
    out(&format!(
        "Com grade {} · com aviso na análise {} · {} campos em {} faixas · {} cues novos · {} grades novas",
        s.with_grid, s.with_warnings, s.fields_changed, s.tracks_changed, s.cues_new, s.grids_new
    ));
    for e in &s.new_samples {
        out(&format!("  nova: {e}"));
    }
    if !apply {
        out("Nada foi gravado (prévia). Use --apply para importar.");
        return Ok(());
    }
    let now = jiff::Timestamp::now().as_second();
    if copy_new && s.new > 0 {
        let r = djpro_device_import::copy_new(&mut conn, &source, &plan, now)
            .map_err(|e| anyhow::anyhow!("{} ({})", e, e.code()))?;
        out(&format!(
            "Faixas novas copiadas para a biblioteca: {} · já estavam lá: {} · falhas: {}",
            r.copied,
            r.already_there,
            r.failed.len()
        ));
        for f in &r.failed {
            out(&format!("  falhou: {f}"));
        }
        // Refaz o plano: as cópias agora são faixas da biblioteca.
        plan = djpro_device_import::build_plan(&conn, &source, overwrite)
            .map_err(|e| anyhow::anyhow!("{} ({})", e, e.code()))?;
    }
    djpro_device_import::apply(&mut conn, &plan, now)
        .map_err(|e| anyhow::anyhow!("{} ({})", e, e.code()))?;
    out("Importado na biblioteca do DJPro (desfaça pelo histórico). O pendrive não foi alterado.");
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
    let cancel = CancelToken::default();
    let mut found = locate(&conn, None, &roots, &cancel)?;
    // Camada do hash do áudio: um arquivo por vez, em ordem de caminho (spec §13.5).
    let search = djpro_scan::relocate::audio_search(&conn, &found, &roots, &cancel)?;
    if !search.is_empty() {
        out(&format!(
            "Conferindo o áudio de {} arquivos (pode demorar)…",
            search.files.len()
        ));
        let hashed: Vec<(PathBuf, String)> = search
            .files
            .iter()
            .filter_map(|p| {
                let h = djpro_audio::verify_file(p, true).ok()?.audio_hash?;
                Some((p.clone(), h))
            })
            .collect();
        found.extend(djpro_scan::relocate::match_audio(&search.wanted, &hashed));
    }
    out(&format!(
        "{missing} faixas ausentes · {} candidatos",
        found.len()
    ));
    let level = |l: MatchLevel| match l {
        MatchLevel::RelPath => "caminho",
        MatchLevel::NameSize => "nome+tamanho",
        MatchLevel::AudioHash => "hash do áudio",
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
