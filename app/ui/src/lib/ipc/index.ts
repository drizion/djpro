/**
 * Camada IPC tipada: único lugar da UI que chama `invoke`/`listen`.
 * Os tipos espelham os DTOs de `app/src-tauri/src/{commands,scan}.rs`.
 * TODO(fase-1): gerar automaticamente a partir do Rust (ts-rs, feature `ts` do djpro-core).
 */
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { parseWaveform, type Waveform } from '../waveform';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type IpcError = { code: string; detail: string };

export type AudioFormat = 'wav' | 'aiff' | 'flac' | 'mp3' | 'm4a' | 'ogg';

export type SourceConfig = {
  path: string;
  absolute_hint: string | null;
  recursive: boolean;
  include: AudioFormat[];
  exclude_globs: string[];
};

export type WorkspaceConfig = {
  workspace: {
    format_version: number;
    id: string;
    name: string;
    created_at: string;
    locale: string;
    theme: string;
  };
  sources: SourceConfig[];
  conversion: { preset: string; apply_to: AudioFormat[]; keep_original: boolean };
  genres: { favorites: string[] };
  modules: Record<string, unknown>;
};

export type WorkspaceDto = { file: string; config: WorkspaceConfig };
export type AppInfo = { version: string; locale: string };
/** Versão nova achada nas Releases do GitHub (`src-tauri/src/updater.rs`). */
export type UpdateInfo = { version: string; current: string; notes: string | null; can_install: boolean };
export type UpdateProgress = { downloaded: number; total: number | null };
/** Relatórios de erro: `available` = o build tem destino; `consent` = escolha do DJ. */
export type TelemetryState = { available: boolean; consent: 'unset' | 'on' | 'off' };
/** Contagem anônima de uso (`src-tauri/src/usage.rs`): mesma forma da telemetria. */
export type UsageState = TelemetryState;
/** Recursos experimentais e Pendrive DJPro (`src-tauri/src/pendrive.rs`). */
export type ExperimentalItem = { id: 'pendrive' | 'pendrive_phrases' | 'device_library' | 'master_db'; available: boolean; enabled: boolean };
export type KeyStatus = { fingerprint: string | null; created: string | null; pendrives: number };
/** Pendrive que a chave de hoje reconhece; `verified` só é verdadeiro com ele conectado e assinatura válida. */
export type KnownPendrive = {
  id: string;
  label: string;
  prepared: string;
  tracks: number | null;
  last_applied: string | null;
  verified: boolean;
};
export type KeyImportPreview = { current: string | null; incoming: string; replaces: boolean };
export type DriveStatus = 'djpro' | 'new' | 'refused';
export type Drive = {
  mount: string;
  label: string;
  filesystem: string;
  total: number;
  free: number;
  status: DriveStatus;
  reason: string | null;
  created: string | null;
  /** Faixas na última aplicação deste computador (registro local). */
  tracks: number | null;
  /** Instante UTC da última aplicação (`AAAA-MM-DDTHH:MM:SSZ`; registros antigos só a data). */
  last_applied: string | null;
};
export type PlanRow = { kind: 'new' | 'updated' | 'trash' | 'conflict'; path: string; size: number; wanted: string | null };
export type PlanSummary = {
  mount: string;
  added: number;
  replaced: number;
  trash: number;
  conflicts: number;
  unchanged: number;
  skipped: number;
  reused: number;
  inPlace: number;
  bytes: number;
  free: number;
  fits: boolean;
  backups: number;
  external_changes: boolean;
  rows: PlanRow[];
  more: number;
};
export type PlanFailed = { code: string; detail: string; items: string[] };
export type PendriveApplied = { added: number; replaced: number; trashed: number; bytes: number; stamp: string; seconds: number };
/** Andamento de uma etapa da aplicação (`pendrive://apply-progress`). */
export type ApplyStep = 'backup' | 'trash' | 'audio' | 'analysis' | 'library' | 'flush' | 'verify';
export type ApplyProgress = { phase: ApplyStep; done: number; total: number; bytes_done: number; bytes_total: number };
/** Resultado do pedido de ejeção: só `ejected` autoriza "pode retirar". */
export type EjectResult = { status: 'ejected' | 'unsupported' | 'failed'; detail: string };
export type PendriveBackup = { stamp: string; bytes: number; items: number; excess: boolean };
export type TrashItem = { stamp: string; path: string; size: number };
export type IntegrationDto = { id: string; name: string; available: boolean };
export type FolderPreview = { audio_files: number; bytes: number };

export type JobProgress = { done: number; total: number | null; stage_key: string };

export type ScanReport = {
  found: number;
  new_or_changed: number;
  unchanged: number;
  missing: number;
  relocated: number;
  unreadable: number;
  unreachable_sources: string[];
  canceled: boolean;
  elapsed_ms: number;
};

export type LibraryStats = {
  total: number;
  total_bytes: number;
  by_format: [string, number][];
  missing_artist: number;
  missing_title: number;
  missing_genre: number;
  /** Com gênero que o DJ ainda não confirmou (não ensina o módulo de gênero). */
  genre_unconfirmed: number;
  missing_bpm: number;
  low_bitrate: number;
  corrupt: number;
  missing_files: number;
  possible_duplicates: number;
};

export type ScanDone = { report: ScanReport; stats: LibraryStats };

// ---- Biblioteca (spec §10) ----

export type View =
  | 'all'
  | 'no-genre'
  | 'no-bpm'
  | 'unreadable'
  | 'missing'
  | 'dirty'
  | 'review'
  | 'genre-unconfirmed';

/** Quem sustenta o gênero da faixa (spec §11.2.2): só `confirmed` ensina o módulo de gênero. */
export type GenreState = 'confirmed' | 'file' | 'unreviewed' | 'doubtful';
export type SortColumn =
  | 'artist'
  | 'title'
  | 'genre'
  | 'bpm'
  | 'key'
  | 'energy'
  | 'rating'
  | 'duration'
  | 'format'
  | 'added'
  /** Ordem da playlist aberta (só vale com `playlist`). */
  | 'position';

export type FolderFilter = { source: number; path: string };

/** Pasta com o total de faixas dentro dela (subpastas incluídas); `path` relativo à fonte. */
export type FolderCount = { path: string; tracks: number };

/** Pasta raiz adicionada à área, com as pastas internas que têm faixas. */
export type SourceFolders = { id: number; root_path: string; tracks: number; folders: FolderCount[] };

/** Artista com o total de faixas. */
export type ArtistCount = { name: string; tracks: number };

export type TrackQuery = {
  view: View;
  genre: number | null;
  /** Pasta escolhida na lateral (com subpastas). */
  folder: FolderFilter | null;
  /** Só as faixas desta playlist manual. */
  playlist?: number | null;
  /** Qualquer um destes gêneros (filtro avançado do Garimpo). */
  genres?: number[];
  /** Qualquer um destes artistas. */
  artists?: string[];
  /** Qualquer uma destas notas (0 = sem nota). */
  ratings?: number[];
  /** BPM dentro de qualquer uma destas faixas [mín, máx]. */
  bpm_ranges?: [number, number][];
  /** Qualquer um destes tons (ex.: `8A`). */
  keys?: string[];
  /** Energia entre [mín, máx], 1–10. */
  energy?: [number, number] | null;
  search: string;
  sort: SortColumn;
  descending: boolean;
  offset: number;
  limit: number;
};

export type TrackRow = {
  id: number;
  rel_path: string;
  title: string | null;
  artist: string | null;
  album: string | null;
  version: string | null;
  genre_id: number | null;
  genre: string | null;
  genre_color: string | null;
  genre_state: GenreState;
  rating: number;
  bpm: number | null;
  key: string | null;
  year: number | null;
  comment: string | null;
  duration_ms: number | null;
  format: string;
  bitrate: number | null;
  status: 'ok' | 'missing' | 'corrupt' | 'to_review';
  dirty: boolean;
  /** Marcada no Garimpo para revisar/remover. */
  review: boolean;
  /** Hash da capa (arquivos no cache da área; ver `artworkThumbUrl`). */
  artwork: string | null;
  /** Energia 1–10 (módulo de energia). */
  energy: number | null;
  /** Loudness integrado (LUFS). */
  lufs: number | null;
};

/** Imagem de capa guardada no cache da área (spec §10.5). */
export type Artwork = { id: number; hash: string; mime: string; width: number; height: number };

export type ArtworkDone = { checked: number; found: number; canceled: boolean };

/** URL da miniatura de uma capa (protocolo `asset:`), a partir da pasta de `artworkDir`. */
export function artworkThumbUrl(dir: string, hash: string): string {
  // Mesmo separador da pasta: o escopo do `asset:` compara o caminho exato (Windows usa `\`).
  const sep = dir.includes('\\') ? '\\' : '/';
  return convertFileSrc(`${dir}${sep}${hash}.thumb.jpg`);
}

export type TrackPage = { rows: TrackRow[]; total: number };

export type GenreCount = {
  id: number;
  name: string;
  parent: number | null;
  color: string;
  favorite: boolean;
  sort_order: number;
  tracks: number;
  aliases: string[];
};

/** Resultado de uma operação de gênero (a UI recarrega a tabela). */
export type GenreResult = { action: ActionSummary | null; can_undo: boolean; can_redo: boolean };

export type Field =
  | 'title'
  | 'artist'
  | 'album'
  | 'version'
  | 'genre'
  | 'rating'
  | 'bpm'
  | 'key'
  | 'year'
  | 'comment'
  | 'review'
  | 'artwork'
  | 'energy'
  | 'lufs';

export type Edit = { field: Field; value: string | null };

export type ActionSummary = {
  id: number;
  description_key: string;
  args_json: string | null;
  tracks: number[];
};

export type ChangeResult = {
  action: ActionSummary | null;
  rows: TrackRow[];
  can_undo: boolean;
  can_redo: boolean;
};

/** Prévia da extração do nome do arquivo (spec §10.4). */
export type PreviewRow = {
  id: number;
  file_name: string;
  /** Padrão que casou; `null` se nenhum casou. */
  pattern: string | null;
  fields: { field: string; value: string }[];
};

/** Sugestões dos módulos de automação (spec §13). */
export type PendingSuggestion = {
  id: number;
  track_id: number;
  module: string;
  field: string;
  value_json: string;
  confidence: number;
  alternatives_json: string | null;
};
/** Preparo do Garimpo: o que sugerir para as próximas faixas (nada é aplicado). */
export type PrepOptions = {
  /** Faixas que ganham sugestão de gênero (calcula o timbre das que ainda não têm). */
  genre: number[];
  /** Faixas sem BPM que ganham sugestão de BPM; `null` não analisa BPM. */
  bpm: { ids: number[]; min: number; max: number; favorites: number[] } | null;
};
export type PrepResult = { timbre: number; bpm: number; genre: number };
export type BpmOptions = {
  only_missing: boolean;
  min_bpm: number;
  max_bpm: number;
  ids: number[] | null;
  /** Andamentos recusados: a análise devolve um diferente deles (reanálise). */
  exclude_bpm?: number[];
  /** BPMs favoritos: desempatam candidatos parecidos e viram alternativas. */
  favorite_bpm?: number[];
};

/** BPM (arredondado) com o total de faixas. */
export type BpmCount = { bpm: number; tracks: number };
export type BpmDone = { analyzed: number; failed: number; canceled: boolean };
/** Análise de tom: só faixas sem tom, ou só estas (reanalisando). */
export type KeyOptions = { only_missing: boolean; ids: number[] | null };
export type KeyDone = BpmDone;
export type EnergyOptions = KeyOptions;
/** Lista inteligente: filtro salvo (JSON da consulta) e quantas faixas tem agora. */
/** Playlist manual ou pasta de playlists (a lateral monta a árvore pelo `parent_id`). */
export type ManualPlaylist = { id: number; parent_id: number | null; name: string; is_folder: boolean; count: number };

export type SmartList = { id: number; name: string; query: string; count: number };

/** Palpite do modelo de gênero para uma faixa, já sem os gêneros que o DJ recusou para ela. */
export type GenreGuess = {
  genre: string;
  /** 0 a 1. */
  confidence: number;
  alternatives: [string, number][];
  /** A família do palpite (o próprio gênero, se não é estilo de nenhuma). */
  family: string;
  /** Confiança na família: a soma dos votos de todos os estilos dela (0 a 1). */
  family_confidence: number;
  /** A família tem estilos: vale mostrar "Família › estilo". */
  has_styles: boolean;
};

/** Um gênero no painel do modelo (spec §11.2.3). */
export type ModelGenre = {
  id: number;
  name: string;
  color: string;
  confirmed: number;
  doubtful: number;
  /** Já tem confirmadas o bastante para ser sugerido. */
  suggestable: boolean;
  /** Família, se este gênero é um estilo. */
  parent: number | null;
};

export type ModelStatus = {
  /** Há modelo treinado para palpitar. */
  ready: boolean;
  /** Acerto estimado só sobre as confirmadas (0 a 1); muda a cada treino do modelo. */
  accuracy: number;
  /** Acerto só da família (0 a 1); igual a `accuracy` sem famílias. */
  family_accuracy: number;
  /** Há famílias (gêneros com estilos): vale mostrar os dois acertos. */
  has_families: boolean;
  /** Faixas na fila Refinar (já são da família, falta o estilo). */
  refine: number;
  learned: number;
  min_per_genre: number;
  genres: ModelGenre[];
  /** Pares de gêneros que o modelo troca entre si; `same_family`: dois estilos da mesma família. */
  confusions: { a: string; b: string; tracks: number; same_family: boolean }[];
  confirmed: number;
  unconfirmed: number;
};

/** Por que o app escolheu a faixa: faltam exemplos do gênero, o arquivo discorda ou o modelo está em dúvida. */
export type TrainWhy = 'seed' | 'disagree' | 'uncertain';
export type TrainItem = { row: TrackRow; why: TrainWhy; guess: GenreGuess | null };

export type TrainNeighbor = {
  id: number;
  title: string | null;
  artist: string | null;
  genre: string | null;
  genre_color: string | null;
  /** 0 a 1. */
  similarity: number;
};
/** Probabilidades do modelo para uma faixa (painel da Biblioteca). */
export type GenreOdds = { ready: boolean; analyzed: boolean; guess: GenreGuess | null };
export type TrainCard = { guess: GenreGuess | null; neighbors: TrainNeighbor[] };

export type ReviewGroup = {
  id: number;
  name: string;
  color: string;
  total: number;
  confirmed: number;
  doubtful: number;
  /** Gênero favorito do DJ: vem primeiro na revisão. */
  favorite: boolean;
  unconfirmed: number;
  /** Das por confirmar, quantas o modelo acha que são de outro gênero. */
  divergent: number;
  /** Acerto do modelo neste gênero (0 a 1), medido nas confirmadas dele; `null` se há poucas. */
  accuracy: number | null;
  /** Quantas confirmadas entraram na medida. */
  checked: number;
  /** Família, se este gênero é um estilo. */
  parent: number | null;
};
/** Uma família na revisão: o acerto de só a família e o total dos estilos dela. */
export type ReviewFamily = {
  id: number;
  name: string;
  color: string;
  favorite: boolean;
  accuracy: number | null;
  checked: number;
  tracks: number;
  confirmed: number;
};
/** Uma faixa que já é da família e espera o estilo (fila Refinar). */
export type RefineItem = { row: TrackRow; guess: GenreGuess | null };
export type RefineQueue = { total: number; items: RefineItem[] };
export type ReviewOverview = {
  model_ready: boolean;
  confirmed: number;
  unconfirmed: number;
  divergent: number;
  groups: ReviewGroup[];
  families: ReviewFamily[];
};
export type ReviewMember = { id: number; title: string | null; artist: string | null; bpm: number | null; confidence: number };
/** "Parecem Funk": as faixas do grupo que o modelo acha de outro gênero. */
export type ReviewCluster = {
  genre: string;
  color: string | null;
  count: number;
  avg_confidence: number;
  members: ReviewMember[];
};
export type ReviewDetail = {
  model_ready: boolean;
  clusters: ReviewCluster[];
  /** Sem divergência forte e com o áudio analisado. */
  agree: number[];
  /** Sem o áudio analisado: o app não opina. */
  unanalyzed: number;
  all: number[];
};

/** Resultado de "Sugerir gênero" (kNN sobre as faixas já classificadas). */
export type GenreReport = {
  suggested: number;
  learned: number;
  genres: number;
  /** Acerto estimado nas faixas já classificadas, 0 a 1. */
  accuracy: number;
  /** Das sugestões, quantas trocam um gênero ainda não confirmado por outro. */
  swaps: number;
  not_analyzed: number;
  not_enough: boolean;
};
/** Fim da análise de energia; `action` é a ação com os LUFS medidos (para desfazer). */
export type EnergyDone = BpmDone & { action: number | null };

/** Resultado de gerar o rekordbox.xml (spec §14.2). */
export type RekordboxReport = { tracks: number; playlists: number; path: string };

/** Beatgrid (ms do arquivo): tempo 1 do primeiro compasso e início de frase de 16 tempos. */
export type Beatgrid = { first_beat_ms: number; phrase_start_ms: number | null };

/**
 * Cue points e loops (spec §10.7.2). Posições em ms do arquivo. Loop = `kind: 'loop'` com
 * `length_ms`; com `slot` é hot loop, sem slot é loop de memória.
 */
export type Cue = {
  id: number;
  kind: 'hot' | 'memory' | 'loop';
  slot: string | null;
  position_ms: number;
  length_ms: number | null;
  label: string | null;
  color: string | null;
  state: 'active' | 'suggested';
};
/** Resultado de marcar o tempo 1: a ação registrada (nula se nada mudou) e o estado de desfazer/refazer. */
export type BeatgridResult = { action: ActionSummary | null; can_undo: boolean; can_redo: boolean };
export type CueResult = { cues: Cue[]; action: ActionSummary | null; can_undo: boolean; can_redo: boolean };

/** Verificar pasta antes de importar (spec §7.5). */
export type FolderCheck = {
  total: number;
  known: number;
  better: number;
  same_or_worse: number;
  new: number;
  bytes_new: number;
  samples: { name: string; verdict: 'known' | 'better' | 'same-or-worse' | 'new' }[];
};

/** Manifesto portátil (spec §7.8): análises levadas de uma biblioteca para outra pela assinatura. */
export type ManifestExport = { exported: number; without_signature: number };
export type ManifestChanges = { tracks_changed: number; fields: number; cues: number; beatgrids: number; suggestions: number };
export type ManifestPreview = {
  entries: number;
  by_audio: number;
  by_file: number;
  by_fingerprint: number;
  unmatched: number;
  changes: ManifestChanges;
  signature_missing: number;
};
export type ManifestImported = { changes: ManifestChanges; can_undo: boolean; can_redo: boolean };

/** Pacote portátil `.djpropack` (`src-tauri/src/package.rs`, spec §7.10). */
export type PackageVariant = 'analyses' | 'full';
export type PackageHeader = {
  format: string;
  version: number;
  created_at: number;
  app_version: string;
  variant: PackageVariant;
  workspace_name: string;
  tracks: number;
  without_signature: number;
  playlists: number;
  sources: { name: string; tracks: number }[];
  audio: { entry: number; source: string; rel_path: string; size: number }[];
  audio_failed: string[];
};
export type PackageEstimate = { tracks: number; audio_bytes: number; without_signature: number };
export type PackageApplied = {
  changes: ManifestChanges;
  playlists: { created: number; reused: number; tracks_added: number; tracks_missing: number; skipped: number };
  unmatched: number;
};
export type PackageDone =
  | { kind: 'exported'; header: PackageHeader }
  | {
      kind: 'imported';
      written: number;
      reused: number;
      renamed: number;
      applied: PackageApplied;
      signature_missing: number;
    };

/** Importar pendrive do Rekordbox (`src-tauri/src/device_import.rs`, spec §14.2.9, experimental). */
export type ImportDrive = { mount: string; label: string; filesystem: string; total: number; pdb: boolean; one_library: boolean };
export type DeviceImportSummary = {
  tracks: number;
  existing: number;
  new: number;
  /** Bytes de áudio das faixas novas. */
  new_bytes: number;
  /** Faixas novas copiadas para a biblioteca (só depois de importar). */
  copied: number;
  no_audio: number;
  with_grid: number;
  with_warnings: number;
  tracks_changed: number;
  fields_changed: number;
  cues_new: number;
  grids_new: number;
  playlists: number;
  playlists_new: number;
  new_samples: string[];
};

/** Importação do rekordbox.xml (spec §14.2). */
export type RekordboxImport = {
  total: number;
  matched: number;
  unmatched: number;
  unmatched_samples: string[];
  tracks_changed: number;
  fields_changed: number;
  cues_new: number;
  can_undo: boolean;
};

/** Exportação (spec §9). Os nomes espelham `djpro-export`. */
export type KeyNotation = 'camelot' | 'musical';
export type FolderBlock =
  | { kind: 'genre'; unknown: string }
  | { kind: 'bpm'; size: number; format: 'range' | 'label'; unknown: string }
  | { kind: 'artist'; unknown: string }
  | { kind: 'rating'; unknown: string }
  | { kind: 'key'; notation: KeyNotation; unknown: string }
  | { kind: 'year'; unknown: string }
  | { kind: 'original' }
  | { kind: 'text'; text: string };
export type NameToken =
  | { kind: 'bpm'; pad: number; decimals: number }
  | { kind: 'genre' }
  | { kind: 'artist' }
  | { kind: 'title' }
  | { kind: 'key'; notation: KeyNotation }
  | { kind: 'rating' }
  | { kind: 'year' }
  | { kind: 'version' }
  | { kind: 'sep'; text: string }
  | { kind: 'text'; text: string };
export type ExportConfig = { folders: FolderBlock[]; name: NameToken[] };
export type ExportNode = {
  name: string;
  count: number;
  bytes: number;
  warn: boolean;
  children: ExportNode[];
  samples: string[];
};
export type ExportPreview = {
  total: number;
  bytes: number;
  conflicts: number;
  too_long: number;
  tree: ExportNode;
  samples: { from: string; to: string }[];
  /** Situação no destino (exportação incremental); `null` sem destino. */
  incremental: ExportIncremental | null;
};
export type ExportIncremental = { fresh: number; unchanged: number; changed: number; blocked: number; bytes: number };
/** Perfil de exportação salvo na área de trabalho; `config` é o JSON de `ExportConfig`. */
export type ExportProfile = { id: number; name: string; config: string; destination: string };
export type ExportProfilePatch = { name?: string; config?: string; destination?: string };
export type ExportDone = {
  copied: number;
  unchanged: number;
  replaced: number;
  failed: { id: number; code: string }[];
  canceled: boolean;
  bytes: number;
  can_undo: boolean;
};

/** Conversão para MP3 320 (spec §8). */
export type ConvertOptions = { formats: string[]; ids: number[] | null };
export type ConvertPreview = { tracks: number; bytes: number; estimated_bytes: number; already: number };
export type ConvertDone = {
  converted: number;
  failed: { id: number; code: string }[];
  canceled: boolean;
  bytes_in: number;
  bytes_out: number;
  can_undo: boolean;
};

/** Central de duplicatas (spec §7.5). */
export type DupLevel = 'identical' | 'same-audio' | 'same-song' | 'version';

/** Andamento do cálculo de assinaturas (hash do áudio + fingerprint, spec §7.4). */
export type SignatureStatus = { done: number; total: number; running: boolean };
export type SignatureDone = { computed: number; failed: number; canceled: boolean };
export type DupMember = {
  id: number;
  rel_path: string;
  source: string;
  format: string;
  bitrate: number | null;
  file_size: number;
  rating: number;
  genre: string | null;
  title: string | null;
  artist: string | null;
  filled: number;
  /** A regra de escolha sugere manter esta. */
  keep: boolean;
};
export type DupGroup = {
  key: string;
  level: DupLevel;
  members: DupMember[];
  recoverable_bytes: number;
  /** Mesma música em mais de um formato: dá para "converter para MP3 320 e manter só ele". */
  convertible: boolean;
};
/** Reconectar pastas (spec §5.3, §7.8). */
/** Consolidar projeto (spec §7.9). */
export type ConsolidateLayout = 'per-source' | 'flat';
export type ConsolidateSource = {
  id: number;
  root: string;
  tracks: number;
  bytes: number;
  missing: number;
  reachable: boolean;
  disk: 'ssd' | 'slow';
};
export type ConsolidatePreview = {
  sources: ConsolidateSource[];
  copy: number;
  already: number;
  reuse: number;
  renamed: number;
  bytes: number;
  free: number | null;
  enough_space: boolean;
  dest_disk: 'ssd' | 'slow';
  parallel: boolean;
  missing: { id: number; title: string; from: string }[];
  samples: { title: string; from: string; to: string; renamed: boolean }[];
  blocked: 'empty' | 'not-a-folder' | 'inside-source' | 'no-tracks' | null;
};
export type ConsolidateDone = {
  moved: number;
  copied: number;
  already: number;
  reused: number;
  failed: { id: number; code: string }[];
  missing: { id: number; title: string; from: string }[];
  released: string[];
  canceled: boolean;
  bytes: number;
  can_undo: boolean;
  workspace: WorkspaceDto | null;
};
export type SourceStatus = { id: number; root: string; reachable: boolean; tracks: number; missing: number };
export type RemapPreview = { found: number; missing: number; mismatched: number };
export type RelocateLevel = 'rel-path' | 'name-size' | 'audio-hash' | 'quick-hash' | 'file-hash';
/** Um disco do qual o projeto depende (issue #104). */
export type ProjectDevice = { mount: string; label: string; removable: boolean; folders: string[] };
export type RelocateCandidate = {
  row: TrackRow;
  path: string;
  level: RelocateLevel;
  confidence: number;
  ambiguous: boolean;
  /** Reconhecido pelo conteúdo e sem concorrente: pode religar sem perguntar. */
  exact: boolean;
  /** Dentro de uma pasta da biblioteca (só esses podem ser religados). */
  inside: boolean;
};
export type RelinkResult = ChangeResult & {
  skipped: { track: number; reason: 'outside-sources' | 'occupied' | 'not-missing' }[];
};

/** Pesos da similaridade (spec §7.6), 0 a 1 cada. */
export type SimilarWeights = { timbre: number; bpm: number; key: number };
/** Uma faixa parecida e o porquê: semelhança de timbre e BPM (0 a 1) e relação de tom. */
export type SimilarItem = {
  row: TrackRow;
  score: number;
  timbre: number;
  bpm: number | null;
  key: 'same' | 'compatible' | 'clash' | null;
};
export type SimilarResult = { items: SimilarItem[]; analyzed: boolean; with_timbre: number; total: number };

/** Deslocamento de cada versão em relação à primeira (comparar A/B). */
export type Alignment = { id: number; offset_ms: number; aligned: boolean };
/** O que o "Aplicar todas" resolve sozinho: grupos de áudio igual (spec §7.5). */
export type DupAuto = { groups: number; files: number; bytes: number };
export type Duplicates = { groups: DupGroup[]; files: number; recoverable_bytes: number; auto: DupAuto };
/** Fim da resolução em massa (`duplicates://done`). */
export type DupBulkDone = {
  groups: number;
  resolved: number;
  trashed: number;
  /** MP3 320 criados (só na conversão). */
  converted: number;
  bytes_freed: number;
  /** Grupos que ficaram para a triagem manual. */
  skipped: {
    key: string;
    reason: 'keep-corrupt' | 'nothing-to-trash' | 'source-corrupt' | 'exists' | 'encode-failed';
  }[];
  failed: { id: number; code: string }[];
  canceled: boolean;
  can_undo: boolean;
  can_redo: boolean;
};
export type ResolveReport = {
  trashed: number;
  failed: { id: number; code: string }[];
  can_undo: boolean;
  can_redo: boolean;
};

/** Resultado de gravar as tags nos arquivos (spec §10.6). */
export type WriteReport = {
  written: number;
  unchanged: number;
  failed: { id: number; code: string }[];
  /** Interrompida pelo usuário: o que faltou continua pendente. */
  canceled: boolean;
  /** Faixas que estavam na fila. */
  total: number;
  rows: TrackRow[];
  pending: number;
};

export type HistoryEntry = {
  action: number;
  at_unix: number;
  origin: string;
  field: string;
  old_value: string | null;
  new_value: string | null;
  undone: boolean;
};

export function isIpcError(e: unknown): e is IpcError {
  return typeof e === 'object' && e !== null && 'code' in e;
}

export const ipc = {
  appInfo: () => invoke<AppInfo>('app_info'),
  trackReveal: (id: number) => invoke<void>('track_reveal', { id }),
  folderReveal: (path: string) => invoke<void>('folder_reveal', { path }),
  updateCheck: () => invoke<UpdateInfo | null>('update_check'),
  updateInstall: () => invoke<void>('update_install'),
  updateRestart: () => invoke<void>('update_restart'),
  updateOpenReleases: () => invoke<void>('update_open_releases'),
  telemetryState: () => invoke<TelemetryState>('telemetry_state'),
  telemetrySet: (enabled: boolean) => invoke<void>('telemetry_set', { enabled }),
  usageState: () => invoke<UsageState>('usage_state'),
  usageSet: (enabled: boolean) => invoke<void>('usage_set', { enabled }),
  telemetryReportFrontend: (kind: string, message: string, stack: string | null) =>
    invoke<void>('telemetry_report_frontend', { kind, message, stack }),
  workspaceCreate: (file: string, name: string) =>
    invoke<WorkspaceDto>('workspace_create', { file, name }),
  workspaceOpen: (file: string) => invoke<WorkspaceDto>('workspace_open', { file }),
  workspaceCurrent: () => invoke<WorkspaceDto | null>('workspace_current'),
  workspaceAddSource: (path: string) => invoke<WorkspaceDto>('workspace_add_source', { path }),
  workspaceRemoveSource: (index: number) =>
    invoke<WorkspaceDto>('workspace_remove_source', { index }),
  workspaceRemoveSourceByRoot: (root: string) =>
    invoke<WorkspaceDto>('workspace_remove_source_by_root', { root }),
  folderPreview: (path: string, recursive: boolean) =>
    invoke<FolderPreview>('folder_preview', { path, recursive }),
  experimentalState: () => invoke<ExperimentalItem[]>('experimental_state'),
  experimentalSet: (id: string, enabled: boolean) => invoke<void>('experimental_set', { id, enabled }),
  pendriveKeyStatus: () => invoke<KeyStatus>('pendrive_key_status'),
  pendriveKeyExport: () => invoke<string>('pendrive_key_export'),
  pendriveKeyImportPreview: (text: string) => invoke<KeyImportPreview>('pendrive_key_import_preview', { text }),
  pendriveKeyImport: (text: string, replace: boolean) => invoke<KeyStatus>('pendrive_key_import', { text, replace }),
  pendriveKeySaveFile: (path: string) => invoke<void>('pendrive_key_save_file', { path }),
  pendriveKeyReadFile: (path: string) => invoke<string>('pendrive_key_read_file', { path }),
  pendriveKnownList: () => invoke<KnownPendrive[]>('pendrive_known_list'),
  pendriveList: () => invoke<Drive[]>('pendrive_list'),
  pendrivePrepare: (mount: string) => invoke<Drive>('pendrive_prepare', { mount }),
  pendrivePlanStart: (mount: string) => invoke<void>('pendrive_plan_start', { mount }),
  pendriveApplyStart: () => invoke<void>('pendrive_apply_start'),
  pendriveCancel: () => invoke<void>('pendrive_cancel'),
  pendriveBackups: (mount: string) => invoke<PendriveBackup[]>('pendrive_backups', { mount }),
  pendriveEject: (mount: string) => invoke<EjectResult>('pendrive_eject', { mount }),
  pendriveRestore: (mount: string, stamp: string) => invoke<void>('pendrive_restore', { mount, stamp }),
  pendriveBackupDelete: (mount: string, stamp: string) => invoke<void>('pendrive_backup_delete', { mount, stamp }),
  pendriveTrashList: (mount: string) => invoke<TrashItem[]>('pendrive_trash_list', { mount }),
  pendriveTrashRestore: (mount: string, stamp: string, path: string) =>
    invoke<void>('pendrive_trash_restore', { mount, stamp, path }),
  integrationsList: () => invoke<IntegrationDto[]>('integrations_list'),
  scanStart: () => invoke<void>('scan_start'),
  scanCancel: () => invoke<void>('scan_cancel'),
  libraryStats: () => invoke<LibraryStats>('library_stats'),
  libraryQuery: (query: TrackQuery) => invoke<TrackPage>('library_query', { query }),
  genresList: () => invoke<GenreCount[]>('genres_list'),
  foldersList: () => invoke<SourceFolders[]>('folders_list'),
  bpmCommon: (limit = 8) => invoke<BpmCount[]>('bpm_common', { limit }),
  artistsList: (search: string, limit = 40) => invoke<ArtistCount[]>('artists_list', { search, limit }),
  tracksUpdate: (ids: number[], edits: Edit[], origin?: 'garimpo', screen?: string) =>
    invoke<ChangeResult>('tracks_update', { ids, edits, origin, screen }),
  historyUndo: () => invoke<ChangeResult>('history_undo'),
  historyRedo: () => invoke<ChangeResult>('history_redo'),
  historyState: () => invoke<{ can_undo: boolean; can_redo: boolean }>('history_state'),
  trackHistory: (id: number) => invoke<HistoryEntry[]>('track_history', { id }),
  filenamePreview: (ids: number[], pattern: string | null) =>
    invoke<PreviewRow[]>('filename_preview', { ids, pattern }),
  filenameApply: (ids: number[], pattern: string | null, fields: string[], overwrite: boolean) =>
    invoke<ChangeResult>('filename_apply', { ids, pattern, fields, overwrite }),
  genreCreate: (name: string, color?: string) =>
    invoke<GenreResult>('genre_create', { name, color: color ?? null }),
  genreRename: (id: number, name: string) => invoke<GenreResult>('genre_rename', { id, name }),
  genreSetColor: (id: number, color: string) => invoke<GenreResult>('genre_set_color', { id, color }),
  genreSetFavorite: (id: number, favorite: boolean) =>
    invoke<GenreResult>('genre_set_favorite', { id, favorite }),
  /** Agrupa gêneros numa família (existente ou nova); `duplicates` são mesclados nela. */
  genreGroup: (family: { id: number } | { name: string }, styles: number[], duplicates: number[]) =>
    invoke<GenreResult & { family: number }>('genre_group', {
      familyId: 'id' in family ? family.id : null,
      familyName: 'name' in family ? family.name : null,
      familyColor: null,
      styles,
      duplicates,
    }),
  /** Põe um gênero numa família, ou o tira dela (`parent` nulo). */
  genreSetParent: (id: number, parent: number | null) => invoke<GenreResult>('genre_set_parent', { id, parent }),
  genreMerge: (from: number, into: number) => invoke<GenreResult>('genre_merge', { from, into }),
  genreDelete: (id: number, destination: number | null) =>
    invoke<GenreResult>('genre_delete', { id, destination }),
  /** Apaga, numa ação só, os gêneros sem música que não são favoritos. */
  genreDeleteEmpty: () => invoke<GenreResult & { deleted: number }>('genre_delete_empty'),
  /** URL tocável do arquivo da faixa (protocolo `asset:`), ou `null` sem backend real. */
  trackAudioUrl: async (id: number): Promise<string | null> => {
    const path = await invoke<string>('track_audio_path', { id });
    return path ? convertFileSrc(path) : null;
  },
  duplicatesList: () => invoke<Duplicates>('duplicates_list'),
  duplicatesAlign: (ids: number[]) => invoke<Alignment[]>('duplicates_align', { ids }),
  relocateSources: () => invoke<SourceStatus[]>('relocate_sources'),
  relocateRemapPreview: (source: number, newRoot: string) =>
    invoke<RemapPreview>('relocate_remap_preview', { source, newRoot }),
  relocateRemapApply: (source: number, newRoot: string) =>
    invoke<ChangeResult>('relocate_remap_apply', { source, newRoot }),
  relocateSearch: (roots: string[]) => invoke<RelocateCandidate[]>('relocate_search', { roots }),
  relocateCancel: () => invoke<void>('relocate_cancel'),
  /** Dispositivos de que as pastas dependem, com os removíveis marcados. */
  projectDevices: (folders: string[]) => invoke<ProjectDevice[]>('project_devices', { folders }),
  relocateApply: (matches: [number, string][]) => invoke<RelinkResult>('relocate_apply', { matches }),
  missingDismiss: (ids: number[], dismissed: boolean) => invoke<ChangeResult>('missing_dismiss', { ids, dismissed }),
  similarTracks: (ids: number[], weights: SimilarWeights, limit = 10) =>
    invoke<SimilarResult>('similar_tracks', { ids, weights, limit }),
  duplicatesIgnore: (key: string) => invoke<void>('duplicates_ignore', { key }),
  duplicatesUnignore: (key: string) => invoke<void>('duplicates_unignore', { key }),
  /** "Limpar" de Para revisar: manda os arquivos das faixas marcadas para a lixeira do SO. */
  reviewClear: () => invoke<ResolveReport>('review_clear'),
  duplicatesResolve: (key: string, keep: number) =>
    invoke<ResolveReport>('duplicates_resolve', { key, keep }),
  /**
   * Resolve em massa os grupos de áudio igual; o andamento chega por `duplicates://*`.
   * `prefer`: faixas que o usuário marcou para manter nos grupos da tela.
   */
  duplicatesApplyAuto: (prefer: number[]) => invoke<void>('duplicates_apply_auto', { prefer }),
  duplicatesApplyCancel: () => invoke<void>('duplicates_apply_cancel'),
  /**
   * Converte para MP3 320 e mantém só ele, em cada grupo pedido: `source` é o arquivo de onde sai o
   * áudio (sem ele, o de melhor qualidade). Os metadados vêm do que tiver mais. Andamento por
   * `duplicates://*`.
   */
  duplicatesConvertStart: (items: { key: string; source: number | null }[]) =>
    invoke<void>('duplicates_convert_start', { items }),
  signatureStatus: () => invoke<SignatureStatus>('signature_status'),
  /** Analisa o som das faixas pendentes; `sources` limita a algumas pastas da biblioteca. */
  signatureStart: (sources?: number[]) => invoke<void>('signature_start', { sources: sources ?? null }),
  signatureCancel: () => invoke<void>('signature_cancel'),
  convertPreview: (options: ConvertOptions) => invoke<ConvertPreview>('convert_preview', { options }),
  convertStart: (options: ConvertOptions) => invoke<void>('convert_start', { options }),
  convertCancel: () => invoke<void>('convert_cancel'),
  bpmStart: (options: BpmOptions) => invoke<void>('bpm_start', { options }),
  bpmCancel: () => invoke<boolean>('bpm_cancel'),
  keyStart: (options: KeyOptions) => invoke<void>('key_start', { options }),
  keyCancel: () => invoke<boolean>('key_cancel'),
  energyStart: (options: EnergyOptions) => invoke<void>('energy_start', { options }),
  energyCancel: () => invoke<boolean>('energy_cancel'),
  genreSuggest: () => invoke<GenreReport>('genre_suggest'),
  /** Garimpo: deixa pronta a sugestão de gênero e de BPM das faixas pedidas (spec §12). */
  garimpoPrepare: (options: PrepOptions) => invoke<PrepResult>('garimpo_prepare', { options }),
  /** "Está certo": o gênero atual das faixas passa a ser confirmado (ensina o módulo). */
  genreConfirm: (ids: number[], origin?: 'garimpo', screen?: string) =>
    invoke<ChangeResult>('genre_confirm', { ids, origin: origin ?? null, screen: screen ?? null }),
  /** "Errado / amplo demais": o gênero fica duvidoso e deixa de ensinar o módulo. */
  genreDoubt: (ids: number[], origin?: 'garimpo', screen?: string) =>
    invoke<ChangeResult>('genre_doubt', { ids, origin: origin ?? null, screen: screen ?? null }),
  /** Painel do modelo: contagens de agora e o acerto do último treino. */
  genreModelStatus: () => invoke<ModelStatus>('genre_model_status'),
  /** Treina o modelo de novo com o que o DJ já confirmou. */
  genreModelRefresh: () => invoke<ModelStatus>('genre_model_refresh'),
  /** Próximo lote para ensinar (treina o modelo antes); `focus` = par de gêneros confundidos. */
  genreTrainQueue: (exclude: number[], focus?: [string, string] | null) =>
    invoke<TrainItem[]>('genre_train_queue', { exclude, focus: focus ?? null }),
  /** Palpite e as 3 confirmadas mais parecidas ("por quê"). */
  genreTrainCard: (id: number) => invoke<TrainCard>('genre_train_card', { id }),
  /** Palpite com porcentagens, mesmo quando concorda com o gênero atual. */
  genreOdds: (id: number) => invoke<GenreOdds>('genre_odds', { id }),
  /** "Tirar esta faixa do treino": o gênero deixa de ser confirmado, sem trocar. */
  genreUntrain: (ids: number[]) => invoke<ChangeResult>('genre_untrain', { ids }),
  /** "Esquecer o treino deste gênero". */
  genreForget: (genre: number) => invoke<ChangeResult>('genre_forget', { genre }),
  genreReview: () => invoke<ReviewOverview>('genre_review'),
  /** Fila Refinar: faixas da família sem estilo, com o estilo que o modelo sugere. */
  genreRefineQueue: (family: number | null) => invoke<RefineQueue>('genre_refine_queue', { family }),
  genreReviewGroup: (genre: number) => invoke<ReviewDetail>('genre_review_group', { genre }),
  playlistList: () => invoke<ManualPlaylist[]>('playlist_list'),
  playlistTracks: (id: number) => invoke<number[]>('playlist_tracks', { id }),
  playlistCreate: (name: string, parentId: number | null, isFolder: boolean) =>
    invoke<ChangeResult & { id: number }>('playlist_create', { name, parentId, isFolder }),
  playlistRename: (id: number, name: string) => invoke<ChangeResult>('playlist_rename', { id, name }),
  playlistMove: (id: number, parentId: number | null) => invoke<ChangeResult>('playlist_move', { id, parentId }),
  playlistDelete: (id: number) => invoke<ChangeResult>('playlist_delete', { id }),
  playlistAddTracks: (id: number, trackIds: number[]) => invoke<ChangeResult>('playlist_add_tracks', { id, trackIds }),
  playlistRemoveTracks: (id: number, trackIds: number[]) =>
    invoke<ChangeResult>('playlist_remove_tracks', { id, trackIds }),
  playlistMoveTracks: (id: number, trackIds: number[], to: number) =>
    invoke<ChangeResult>('playlist_move_tracks', { id, trackIds, to }),
  smartLists: () => invoke<SmartList[]>('smart_lists'),
  smartCreate: (name: string, query: string) => invoke<ChangeResult & { id: number }>('smart_create', { name, query }),
  smartUpdate: (id: number, name: string | null, query: string | null) =>
    invoke<ChangeResult>('smart_update', { id, name, query }),
  smartDelete: (id: number) => invoke<ChangeResult>('smart_delete', { id }),
  /** Ponto do drop (ms) da faixa, se já analisada. */
  trackDrop: (id: number) => invoke<number | null>('track_drop', { id }),
  suggestionsList: (field: Field, minConfidence: number, ids?: number[]) =>
    invoke<PendingSuggestion[]>('suggestions_list', { field, minConfidence, ids: ids ?? null }),
  /** `confirm`: o DJ olhou a faixa ao aceitar, então um gênero sugerido já nasce confirmado. */
  suggestionsAccept: (ids: number[], value?: string, confirm?: boolean) =>
    invoke<ChangeResult>('suggestions_accept', { ids, value: value ?? null, confirm: confirm ?? false }),
  suggestionsReject: (ids: number[]) => invoke<ChangeResult>('suggestions_reject', { ids }),
  exportPreview: (config: ExportConfig, rootName: string, destination?: string, ids?: number[]) =>
    invoke<ExportPreview>('export_preview', { config, rootName, ids: ids ?? null, destination: destination || null }),
  exportProfiles: () => invoke<ExportProfile[]>('export_profiles'),
  exportProfileCreate: (name: string, config: string, destination: string) =>
    invoke<ChangeResult & { id: number }>('export_profile_create', { name, config, destination }),
  exportProfileUpdate: (id: number, patch: ExportProfilePatch) =>
    invoke<ChangeResult>('export_profile_update', { id, patch }),
  exportProfileDelete: (id: number) => invoke<ChangeResult>('export_profile_delete', { id }),
  exportStart: (config: ExportConfig, destination: string, ids?: number[]) =>
    invoke<void>('export_start', { config, destination, ids: ids ?? null }),
  exportCancel: () => invoke<void>('export_cancel'),
  consolidatePreview: (destination: string, layout: ConsolidateLayout) =>
    invoke<ConsolidatePreview>('consolidate_preview', { destination, layout }),
  consolidateStart: (destination: string, layout: ConsolidateLayout) =>
    invoke<void>('consolidate_start', { destination, layout }),
  consolidateCancel: () => invoke<void>('consolidate_cancel'),
  packageEstimate: () => invoke<PackageEstimate>('package_estimate'),
  packageInspect: (path: string) => invoke<PackageHeader>('package_inspect', { path }),
  packageExportStart: (path: string, includeAudio: boolean) =>
    invoke<void>('package_export_start', { path, includeAudio }),
  packageImportStart: (path: string, musicDir: string, overwrite: boolean) =>
    invoke<void>('package_import_start', { path, musicDir, overwrite }),
  packageCancel: () => invoke<void>('package_cancel'),
  rekordboxExport: (config: ExportConfig, copiesRoot: string | null, output: string) =>
    invoke<RekordboxReport>('rekordbox_export', { config, copiesRoot, output }),
  trackBeatgrid: (track: number) => invoke<Beatgrid | null>('track_beatgrid', { track }),
  trackBeatgridSet: (track: number, firstBeatMs: number) =>
    invoke<BeatgridResult>('track_beatgrid_set', { track, firstBeatMs }),
  cueList: (track: number) => invoke<Cue[]>('cue_list', { track }),
  cueSetHot: (track: number, slot: string, positionMs: number, lengthMs: number | null = null) =>
    invoke<CueResult>('cue_set_hot', {
      track,
      slot,
      positionMs: Math.round(positionMs),
      lengthMs: lengthMs === null ? null : Math.round(lengthMs),
    }),
  cueAddLoop: (track: number, positionMs: number, lengthMs: number) =>
    invoke<CueResult>('cue_add_loop', { track, positionMs: Math.round(positionMs), lengthMs: Math.round(lengthMs) }),
  cueAddMemory: (track: number, positionMs: number) =>
    invoke<CueResult>('cue_add_memory', { track, positionMs: Math.round(positionMs) }),
  cueUpdate: (
    track: number,
    cue: number,
    patch: { position_ms?: number; label?: string | null; color?: string; length_ms?: number },
  ) =>
    invoke<CueResult>('cue_update', { track, cue, patch }),
  cueDelete: (track: number, cue: number) => invoke<CueResult>('cue_delete', { track, cue }),
  manifestExport: (path: string) => invoke<ManifestExport>('manifest_export', { path }),
  manifestPreview: (path: string, overwrite: boolean) =>
    invoke<ManifestPreview>('manifest_preview', { path, overwrite }),
  manifestImport: (path: string, overwrite: boolean) =>
    invoke<ManifestImported>('manifest_import', { path, overwrite }),
  deviceImportList: () => invoke<ImportDrive[]>('device_import_list'),
  deviceImportPreview: (mount: string, overwrite: boolean) =>
    invoke<DeviceImportSummary>('device_import_preview', { mount, overwrite }),
  deviceImportApply: (mount: string, overwrite: boolean, copyNew: boolean) =>
    invoke<DeviceImportSummary>('device_import_apply', { mount, overwrite, copyNew }),
  rekordboxImportPreview: (file: string, overwrite: boolean) =>
    invoke<RekordboxImport>('rekordbox_import_preview', { file, overwrite }),
  rekordboxImportApply: (file: string, overwrite: boolean) =>
    invoke<RekordboxImport>('rekordbox_import_apply', { file, overwrite }),
  folderCheck: (path: string) => invoke<FolderCheck>('folder_check', { path }),
  tagsPending: () => invoke<number>('tags_pending'),
  /** Grava as tags dos arquivos pendentes (`ids`) ou de todos. */
  tagsWrite: (ids?: number[]) =>
    invoke<WriteReport>('tags_write', { ids: ids ?? null, genreTag: localStorage.getItem('djpro.genres.tag') ?? 'style' }),
  tagsCancel: () => invoke<void>('tags_cancel'),
  /** Pasta das capas no cache, liberada para o protocolo `asset:`. */
  artworkDir: () => invoke<string>('artwork_dir'),
  artworkCancel: () => invoke<void>('artwork_cancel'),
  artworkInfo: (track: number) => invoke<Artwork | null>('artwork_info', { track }),
  artworkImportFile: (path: string, normalize: boolean) =>
    invoke<Artwork>('artwork_import_file', { path, normalize }),
  /** Imagem crua (colar/arrastar), sem passar por JSON. */
  artworkImportBytes: (bytes: Uint8Array, normalize: boolean) =>
    invoke<Artwork>('artwork_import_bytes', bytes, { headers: { normalize: normalize ? '1' : '0' } }),
  artworkFromFolder: (id: number, normalize: boolean) =>
    invoke<Artwork | null>('artwork_from_folder', { id, normalize }),
  artworkNormalize: (ids: number[]) => invoke<ChangeResult>('artwork_normalize', { ids }),
  /** Waveform de 3 bandas da faixa (decodifica no Rust e guarda em cache). */
  trackWaveform: async (id: number): Promise<Waveform> =>
    parseWaveform(await invoke<ArrayBuffer>('track_waveform', { id })),
};

/** Andamento da busca de ausentes pelo hash do áudio. */
export async function onRelocateProgress(handler: (p: JobProgress) => void): Promise<UnlistenFn> {
  return listen<JobProgress>('relocate://progress', (e) => handler(e.payload));
}

/** Eventos do escaneamento. Devolve uma função que remove todos os ouvintes. */
export async function onSignatureEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: SignatureDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('signature://progress', (e) => handlers.progress(e.payload)),
    listen<SignatureDone>('signature://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('signature://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

/** Eventos da resolução de duplicatas em massa. */
export async function onDuplicatesEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: DupBulkDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('duplicates://progress', (e) => handlers.progress(e.payload)),
    listen<DupBulkDone>('duplicates://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('duplicates://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

/** Prévia e aplicação no Pendrive DJPro. */
export async function onPendriveEvents(handlers: {
  progress: (p: JobProgress) => void;
  plan: (p: PlanSummary) => void;
  applyProgress: (p: ApplyProgress) => void;
  applied: (a: PendriveApplied) => void;
  failed: (e: PlanFailed) => void;
  canceled: () => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('pendrive://progress', (e) => handlers.progress(e.payload)),
    listen<PlanSummary>('pendrive://plan', (e) => handlers.plan(e.payload)),
    listen<ApplyProgress>('pendrive://apply-progress', (e) => handlers.applyProgress(e.payload)),
    listen<PendriveApplied>('pendrive://applied', (e) => handlers.applied(e.payload)),
    listen<PlanFailed>('pendrive://failed', (e) => handlers.failed(e.payload)),
    listen('pendrive://canceled', () => handlers.canceled()),
  ]);
  return () => offs.forEach((off) => off());
}

export async function onConvertEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: ConvertDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('convert://progress', (e) => handlers.progress(e.payload)),
    listen<ConvertDone>('convert://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('convert://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

/** Andamento da gravação de tags nos arquivos. */
export type TagsProgress = { done: number; total: number; failed: number; file: string };

/** Fim da leitura das capas embutidas (depois de abrir a área ou escanear). */
export const onArtworkDone = (handler: (d: ArtworkDone) => void): Promise<UnlistenFn> =>
  listen<ArtworkDone>('artwork://done', (e) => handler(e.payload));

/** Andamento da leitura das capas embutidas (aparece na fila de processos). */
export const onArtworkProgress = (handler: (p: JobProgress) => void): Promise<UnlistenFn> =>
  listen<JobProgress>('artwork://progress', (e) => handler(e.payload));

export const onTagsProgress = (handler: (p: TagsProgress) => void): Promise<UnlistenFn> =>
  listen<TagsProgress>('tags://progress', (e) => handler(e.payload));

export async function onBpmEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: BpmDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('bpm://progress', (e) => handlers.progress(e.payload)),
    listen<BpmDone>('bpm://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('bpm://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

export async function onKeyEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: KeyDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('key://progress', (e) => handlers.progress(e.payload)),
    listen<KeyDone>('key://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('key://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

export async function onEnergyEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: EnergyDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('energy://progress', (e) => handlers.progress(e.payload)),
    listen<EnergyDone>('energy://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('energy://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

export async function onExportEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: ExportDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('export://progress', (e) => handlers.progress(e.payload)),
    listen<ExportDone>('export://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('export://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

export async function onConsolidateEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: ConsolidateDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('consolidate://progress', (e) => handlers.progress(e.payload)),
    listen<ConsolidateDone>('consolidate://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('consolidate://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

export async function onPackageEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: PackageDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('package://progress', (e) => handlers.progress(e.payload)),
    listen<PackageDone>('package://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('package://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

export async function onScanEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: ScanDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('scan://progress', (e) => handlers.progress(e.payload)),
    listen<ScanDone>('scan://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('scan://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

/** Progresso do download da atualização. */
export function onUpdateProgress(handler: (p: UpdateProgress) => void): Promise<UnlistenFn> {
  return listen<UpdateProgress>('update://progress', (e) => handler(e.payload));
}
