/**
 * Estado da Biblioteca (spec §10): consulta, páginas carregadas para a tabela virtualizada,
 * seleção, gêneros, edição e desfazer/refazer (spec §4.4).
 */
import { genreChoices as pureChoices } from '../genres';
import type { FilterFields } from '../filters';
import {
  artworkThumbUrl,
  ipc,
  isIpcError,
  onBpmEvents,
  onEnergyEvents,
  onKeyEvents,
  onTagsProgress,
  type TagsProgress,
  type ActionSummary,
  type ChangeResult,
  type GenreResult,
  type PendingSuggestion,
  type ManualPlaylist,
  type SmartList,
  type Edit,
  type GenreCount,
  type SourceFolders,
  type LibraryStats,
  type WriteReport,
  type SortColumn,
  type TrackQuery,
  type TrackRow,
  type View,
} from '../ipc';
import { t, tError } from '../i18n';
import { enqueue, finishJob, finishTags } from './jobs.svelte';
import { toast } from './toast.svelte';

export const PAGE = 200;

export const lib = $state<{
  query: TrackQuery;
  total: number;
  /** Páginas carregadas por índice (0 = linhas 0–199). */
  pages: Record<number, TrackRow[]>;
  /** Faixas selecionadas, por id. Guarda a linha para o inspetor não depender da página. */
  selected: Record<number, TrackRow>;
  /** Âncora para seleção com Shift. */
  anchor: number | null;
  genres: GenreCount[];
  /** Pastas adicionadas e suas subpastas, para a lateral. */
  folders: SourceFolders[];
  stats: LibraryStats | null;
  canUndo: boolean;
  canRedo: boolean;
  /** Faixas com alterações ainda não gravadas nos arquivos. */
  pending: number;
  /** Gravar sozinho depois de alguns segundos sem editar (spec §10.6). */
  autoWrite: boolean;
  writing: boolean;
  /** Andamento da gravação de tags (só enquanto grava). */
  writeProgress: TagsProgress | null;
  loading: boolean;
  /** Sugestões de BPM pendentes (qualquer confiança). */
  suggestions: PendingSuggestion[];
  /** Análise de BPM em andamento. */
  bpmJob: { done: number; total: number } | null;
  /** Sugestões de tom pendentes (qualquer confiança). */
  keySuggestions: PendingSuggestion[];
  /** Análise de tom em andamento. */
  keyJob: { done: number; total: number } | null;
  /** Sugestões de energia pendentes. */
  energySuggestions: PendingSuggestion[];
  /** Análise de loudness/energia em andamento. */
  energyJob: { done: number; total: number } | null;
  /** Sugestões de gênero pendentes. */
  genreSuggestions: PendingSuggestion[];
  /** "Sugerir gênero" em andamento. */
  genreBusy: boolean;
  /** Playlists manuais e pastas de playlists. */
  playlists: ManualPlaylist[];
  /** Listas inteligentes (filtros salvos). */
  smartLists: SmartList[];
  /** Lista inteligente aberta (o filtro atual veio dela). */
  activeSmart: number | null;
  /** Pasta das capas no cache (`null` até carregar ou sem backend). */
  artworkDir: string | null;
  /** Normalizar capas novas para CDJ/XDJ (JPEG quadrado até 800 px). */
  artworkNormalize: boolean;
}>({
  query: { view: 'all', genre: null, folder: null, search: '', sort: 'artist', descending: false, offset: 0, limit: PAGE },
  total: 0,
  pages: {},
  selected: {},
  anchor: null,
  genres: [],
  folders: [],
  stats: null,
  canUndo: false,
  canRedo: false,
  pending: 0,
  autoWrite: localStorage.getItem('djpro.autoWrite') === '1',
  writing: false,
  writeProgress: null,
  loading: false,
  suggestions: [],
  bpmJob: null,
  keySuggestions: [],
  keyJob: null,
  energySuggestions: [],
  energyJob: null,
  genreSuggestions: [],
  genreBusy: false,
  playlists: [],
  smartLists: [],
  activeSmart: null,
  artworkDir: null,
  artworkNormalize: localStorage.getItem('djpro.artworkNormalize') !== '0',
});

/** Geração da consulta: respostas de consultas antigas são descartadas. */
let generation = 0;
const inflight = new Set<number>();

function fail(e: unknown): void {
  toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
  console.error(e);
}

export function rowAt(index: number): TrackRow | undefined {
  return lib.pages[Math.floor(index / PAGE)]?.[index % PAGE];
}

async function loadPage(page: number): Promise<void> {
  if (lib.pages[page] || inflight.has(page)) return;
  const gen = generation;
  inflight.add(page);
  try {
    const res = await ipc.libraryQuery({ ...lib.query, offset: page * PAGE, limit: PAGE });
    if (gen !== generation) return;
    lib.pages[page] = res.rows;
    lib.total = res.total;
  } catch (e) {
    fail(e);
  } finally {
    inflight.delete(page);
  }
}

/** Garante que as linhas [first, last] estejam carregadas. */
export function ensureRange(first: number, last: number): void {
  for (let p = Math.floor(first / PAGE); p <= Math.floor(last / PAGE); p++) void loadPage(p);
}

/** Refaz a consulta do zero (mudou filtro, busca ou ordenação). */
export async function reload(): Promise<void> {
  generation++;
  inflight.clear();
  lib.pages = {};
  lib.loading = true;
  await loadPage(0);
  lib.loading = false;
}

export async function refreshSidebar(): Promise<void> {
  try {
    const [genres, folders, stats, hist, pending, suggestions, keySuggestions, energySuggestions, genreSuggestions, smart, playlists] =
      await Promise.all([
      ipc.genresList(),
      ipc.foldersList(),
      ipc.libraryStats(),
      ipc.historyState(),
      ipc.tagsPending(),
      ipc.suggestionsList('bpm', 0),
      ipc.suggestionsList('key', 0),
      ipc.suggestionsList('energy', 0),
      ipc.suggestionsList('genre', 0),
      ipc.smartLists(),
      ipc.playlistList(),
    ]);
    lib.genres = genres;
    lib.folders = folders;
    lib.stats = stats;
    lib.canUndo = hist.can_undo;
    lib.canRedo = hist.can_redo;
    lib.pending = pending;
    lib.suggestions = suggestions;
    lib.keySuggestions = keySuggestions;
    lib.energySuggestions = energySuggestions;
    lib.genreSuggestions = genreSuggestions;
    lib.smartLists = smart;
    lib.playlists = playlists;
    // A playlist aberta pode ter sumido (apagada, ou criação desfeita).
    if (lib.query.playlist != null && !playlists.some((p) => p.id === lib.query.playlist)) setView('all');
    // A lista aberta pode ter sumido (apagada, ou criação desfeita).
    if (lib.activeSmart != null && !smart.some((l) => l.id === lib.activeSmart)) lib.activeSmart = null;
  } catch (e) {
    fail(e);
  }
}

/** Recarrega só as sugestões de BPM e de gênero (o preparo do Garimpo as renova em segundo plano). */
export async function refreshAutoSuggestions(): Promise<void> {
  try {
    const [bpm, genre] = await Promise.all([ipc.suggestionsList('bpm', 0), ipc.suggestionsList('genre', 0)]);
    lib.suggestions = bpm;
    lib.genreSuggestions = genre;
  } catch (e) {
    console.error(e);
  }
}

export async function initLibrary(): Promise<void> {
  await Promise.all([reload(), refreshSidebar(), loadArtworkDir()]);
}

async function loadArtworkDir(): Promise<void> {
  try {
    lib.artworkDir = (await ipc.artworkDir()) || null;
  } catch (e) {
    console.error(e);
  }
}

export function setView(view: View, genre: number | null = null): void {
  lib.activeSmart = null;
  closePlaylist();
  lib.query.view = view;
  lib.query.genre = genre;
  lib.query.folder = null;
  clearSelection();
  void reload();
}

/** Mostra todas as faixas de uma pasta (e das subpastas). `path` vazio = a pasta raiz inteira. */
export function setFolder(source: number, path: string): void {
  lib.activeSmart = null;
  closePlaylist();
  lib.query.view = 'all';
  lib.query.genre = null;
  lib.query.folder = { source, path };
  clearSelection();
  void reload();
}

let searchTimer: ReturnType<typeof setTimeout> | undefined;
export function setSearch(text: string): void {
  lib.query.search = text;
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => void reload(), 180);
}

export function toggleSort(col: SortColumn): void {
  if (lib.query.sort === col) lib.query.descending = !lib.query.descending;
  else {
    lib.query.sort = col;
    lib.query.descending = col === 'rating' || col === 'added';
  }
  void reload();
}

// ---- Seleção ----

export function clearSelection(): void {
  lib.selected = {};
  lib.anchor = null;
}

export function isSelected(id: number): boolean {
  return id in lib.selected;
}

export function selectedRows(): TrackRow[] {
  return Object.values(lib.selected);
}

/** Clique numa linha: simples, Ctrl/Cmd (alterna) ou Shift (intervalo a partir da âncora). */
export function select(index: number, mods: { toggle?: boolean; range?: boolean } = {}): void {
  const row = rowAt(index);
  if (!row) return;
  if (mods.range && lib.anchor !== null) {
    const [a, b] = [Math.min(lib.anchor, index), Math.max(lib.anchor, index)];
    const next: Record<number, TrackRow> = mods.toggle ? { ...lib.selected } : {};
    for (let i = a; i <= b; i++) {
      const r = rowAt(i);
      if (r) next[r.id] = r;
    }
    lib.selected = next;
    return;
  }
  if (mods.toggle) {
    if (row.id in lib.selected) delete lib.selected[row.id];
    else lib.selected[row.id] = row;
  } else {
    lib.selected = { [row.id]: row };
  }
  lib.anchor = index;
}

/** Seleciona uma faixa que pode nem estar na lista atual (ex.: vinda das "Parecidas"). */
export function selectRow(row: TrackRow): void {
  lib.selected = { [row.id]: row };
  lib.anchor = null;
}

/** Seleciona todas as linhas já carregadas (Ctrl+A). */
export function selectAllLoaded(): void {
  const next: Record<number, TrackRow> = {};
  for (const page of Object.values(lib.pages)) for (const r of page) next[r.id] = r;
  lib.selected = next;
}

// ---- Edição e histórico ----

/// Quem precisa saber que uma análise de BPM terminou (o painel da onda relê a grade da faixa aberta).
const bpmDoneListeners = new Set<() => void>();
export function onBpmFinished(fn: () => void): () => void {
  bpmDoneListeners.add(fn);
  return () => bpmDoneListeners.delete(fn);
}

const rowListeners = new Set<(rows: TrackRow[]) => void>();

/** Avisa quando linhas de faixas mudam (edição, desfazer, refazer), para outras telas (Garimpo). */
export function onRowsChanged(fn: (rows: TrackRow[]) => void): () => void {
  rowListeners.add(fn);
  return () => rowListeners.delete(fn);
}

/** Substitui as linhas alteradas nas páginas carregadas e na seleção. */
function patchRows(rows: TrackRow[]): void {
  for (const fn of rowListeners) fn(rows);
  const byId = new Map(rows.map((r) => [r.id, r]));
  for (const page of Object.values(lib.pages)) {
    page.forEach((r, i) => {
      const n = byId.get(r.id);
      if (n) page[i] = n;
    });
  }
  for (const r of rows) if (r.id in lib.selected) lib.selected[r.id] = r;
}

function describe(res: { action: ActionSummary | null }): string {
  if (!res.action) return '';
  const args = JSON.parse(res.action.args_json ?? '{}') as Record<string, unknown> & {
    count?: number;
    fields?: string[];
  };
  const fields = (args.fields ?? []).map((f) => t(`field-${f}`)).join(', ');
  return t(res.action.description_key, { ...args, count: args.count ?? 0, fields });
}

let autoTimer: ReturnType<typeof setTimeout> | undefined;
/** Segundos sem edição antes da gravação automática. */
export const AUTO_WRITE_SECONDS = 5;

function scheduleAutoWrite(): void {
  clearTimeout(autoTimer);
  if (lib.autoWrite && lib.pending > 0) autoTimer = setTimeout(() => void writeTags(), AUTO_WRITE_SECONDS * 1000);
}

const historyListeners = new Set<() => void>();

/** Avisa quando algo entra, sai ou volta no histórico (telas com dados próprios recarregam). */
export function onHistoryChange(fn: () => void): () => void {
  historyListeners.add(fn);
  return () => historyListeners.delete(fn);
}

function afterChange(res: ChangeResult): void {
  for (const fn of historyListeners) fn();
  patchRows(res.rows);
  // Restaurar/remover arquivos muda quais faixas existem; mexer na playlist aberta muda a tabela.
  const key = res.action?.description_key ?? '';
  if (key.startsWith('history-dup') || key === 'history-review-clear' || (key.startsWith('history-playlist') && lib.query.playlist != null)) void reload();
  lib.canUndo = res.can_undo;
  lib.canRedo = res.can_redo;
  void refreshSidebar().then(scheduleAutoWrite);
}

export async function applyEdits(
  edits: Edit[],
  ids = Object.keys(lib.selected).map(Number),
  origin?: 'garimpo',
): Promise<void> {
  if (!ids.length) return;
  try {
    afterChange(await ipc.tracksUpdate(ids, edits, origin, origin ?? 'biblioteca'));
  } catch (e) {
    fail(e);
  }
}

/** Desfazer/refazer uma consolidação muda as pastas do `.djpro`: relê a área de trabalho. */
async function syncWorkspaceAfter(res: { action: ActionSummary | null }): Promise<void> {
  if (res.action?.description_key !== 'history-consolidate') return;
  const [{ workspace }, current] = await Promise.all([import('./workspace.svelte'), ipc.workspaceCurrent()]);
  if (current) workspace.current = current;
}

export async function undo(): Promise<void> {
  try {
    const res = await ipc.historyUndo();
    if (!res.action) return toast(t('history-nothing-undo'));
    afterChange(res);
    await syncWorkspaceAfter(res);
    toast(t('history-undone', { what: describe(res) }), 'info', { label: t('action-redo'), run: redo });
  } catch (e) {
    fail(e);
  }
}

export async function redo(): Promise<void> {
  try {
    const res = await ipc.historyRedo();
    if (!res.action) return toast(t('history-nothing-redo'));
    afterChange(res);
    await syncWorkspaceAfter(res);
    toast(t('history-redone', { what: describe(res) }), 'info', { label: t('action-undo'), run: undo });
  } catch (e) {
    fail(e);
  }
}

export { describe as describeChange, afterChange as applyChangeResult };

// ---- Gravação nas tags dos arquivos (spec §10.6) ----

export function setAutoWrite(on: boolean): void {
  lib.autoWrite = on;
  localStorage.setItem('djpro.autoWrite', on ? '1' : '0');
  if (on && lib.pending > 0) scheduleAutoWrite();
  else clearTimeout(autoTimer);
}

const tagsWritingListeners = new Set<() => Promise<void>>();

/** Roda (e espera) antes de gravar tags: o player se solta do arquivo que vai ser trocado. */
export function onTagsWriting(fn: () => Promise<void>): () => void {
  tagsWritingListeners.add(fn);
  return () => tagsWritingListeners.delete(fn);
}

const tagsWrittenListeners = new Set<() => void>();

/**
 * Avisa quando uma gravação de tags termina (com sucesso ou não). Gravar troca o arquivo por uma
 * cópia nova, então quem lê o arquivo em streaming (o player) precisa reabri-lo.
 */
export function onTagsWritten(fn: () => void): () => void {
  tagsWrittenListeners.add(fn);
  return () => tagsWrittenListeners.delete(fn);
}

/** Grava as tags das faixas selecionadas (`ids`) ou de todas as pendentes. */
export async function writeTags(ids?: number[]): Promise<void> {
  if (lib.writing) return;
  clearTimeout(autoTimer);
  lib.writing = true;
  lib.writeProgress = null;
  const off = await onTagsProgress((p) => (lib.writeProgress = p));
  try {
    await Promise.all([...tagsWritingListeners].map((fn) => fn()));
    const report: WriteReport = await ipc.tagsWrite(ids);
    finishTags(report);
    patchRows(report.rows);
    lib.pending = report.pending;
    void refreshSidebar();
    if (report.canceled) {
      toast(t('tags-canceled', { done: report.written + report.unchanged, total: report.total }));
    } else if (report.failed.length) {
      toast(t('tags-write-failed', { count: report.failed.length }), 'error');
    } else if (report.written + report.unchanged > 0) {
      toast(t('tags-written', { count: report.written + report.unchanged }));
    }
  } catch (e) {
    finishTags(null, isIpcError(e) ? e.code : null);
    fail(e);
  } finally {
    off();
    lib.writing = false;
    lib.writeProgress = null;
    for (const fn of tagsWrittenListeners) fn();
  }
}

/** Para a gravação depois do arquivo atual; o que falta continua pendente. */
export function cancelWrite(): void {
  void ipc.tagsCancel();
}

// ---- Extrair do nome do arquivo (spec §10.4) ----

/** Aplica a extração como uma única ação; o aviso oferece desfazer. */
export async function extractFromFilename(
  ids: number[],
  pattern: string | null,
  fields: string[],
  overwrite: boolean,
): Promise<void> {
  try {
    const res = await ipc.filenameApply(ids, pattern, fields, overwrite);
    if (!res.action) return toast(t('filename-nothing'));
    afterChange(res);
    toast(describe(res), 'info', { label: t('action-undo'), run: undo });
  } catch (e) {
    fail(e);
  }
}

// ---- Gerenciador de gêneros (spec §11) ----

/** Roda uma operação de gênero: recarrega tabela e navegação e avisa com Desfazer. */
export async function genreOp(run: () => Promise<GenreResult>): Promise<boolean> {
  try {
    const res = await run();
    lib.canUndo = res.can_undo;
    lib.canRedo = res.can_redo;
    if (lib.query.genre !== null && !lib.genres.some((g) => g.id === lib.query.genre)) lib.query.genre = null;
    await Promise.all([reload(), refreshSidebar()]);
    if (res.action) toast(describe(res), 'info', { label: t('action-undo'), run: undo });
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

// ---- Módulo de BPM: sugestões (spec §13) ----

/** Confiança padrão a partir da qual "aceitar sugestões" age em lote (spec §13.3). */
export const BPM_BATCH_CONFIDENCE = 0.9;
const CONFIDENCE_KEY = 'djpro.bpmConfidence';

function loadConfidence(): number {
  const v = Number(localStorage.getItem(CONFIDENCE_KEY));
  return v >= 0.5 && v <= 1 ? v : BPM_BATCH_CONFIDENCE;
}

/** Mínimo de confiança (0,5–1) das sugestões aceitas em lote; ajustável nos Ajustes. */
const FAVORITES_KEY = 'djpro.bpmFavorites';

function loadFavorites(): number[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(FAVORITES_KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((n): n is number => typeof n === 'number' && n >= 30 && n <= 320) : [];
  } catch {
    return [];
  }
}

/** Confiança mínima do lote e BPMs favoritos (os andamentos que o DJ mais usa). */
export const bpmPref = $state({ confidence: loadConfidence(), favorites: loadFavorites() });

/** Liga/desliga um BPM favorito (ordenado, sem repetir). */
export function toggleFavoriteBpm(bpm: number): void {
  const v = Math.round(bpm * 100) / 100;
  const next = bpmPref.favorites.includes(v) ? bpmPref.favorites.filter((b) => b !== v) : [...bpmPref.favorites, v];
  bpmPref.favorites = next.sort((a, b) => a - b);
  localStorage.setItem(FAVORITES_KEY, JSON.stringify(bpmPref.favorites));
}

export function setBpmConfidence(fraction: number): void {
  const v = Math.min(1, Math.max(0.5, Math.round(fraction * 100) / 100));
  bpmPref.confidence = v;
  if (v === BPM_BATCH_CONFIDENCE) localStorage.removeItem(CONFIDENCE_KEY);
  else localStorage.setItem(CONFIDENCE_KEY, String(v));
}

export const bpmRanges = {
  default: { min_bpm: 75, max_bpm: 165 },
  fast: { min_bpm: 160, max_bpm: 180 },
  slow: { min_bpm: 60, max_bpm: 110 },
} as const;
export type BpmRange = keyof typeof bpmRanges;

export const highConfidence = (): PendingSuggestion[] =>
  lib.suggestions.filter((s) => s.confidence >= bpmPref.confidence);

export const suggestionFor = (trackId: number): PendingSuggestion | undefined =>
  lib.suggestions.find((s) => s.track_id === trackId);

/** BPMs recusados nesta sessão, por faixa: a reanálise procura um andamento diferente deles. */
export const refusedBpm = new Map<number, number[]>();

/** Reanalisa uma faixa dizendo que a sugestão atual (e as já recusadas) não é o BPM dela. */
export async function reanalyzeBpm(trackId: number, range: BpmRange = 'default'): Promise<void> {
  const s = suggestionFor(trackId);
  const list = refusedBpm.get(trackId) ?? [];
  if (s) list.push(Number(s.value_json));
  refusedBpm.set(trackId, list);
  await analyzeBpm(range, [trackId], list);
}

/** Analisa o BPM das faixas sem BPM (ou das selecionadas, reanalisando). */
export async function analyzeBpm(range: BpmRange, ids?: number[], exclude: number[] = []): Promise<void> {
  // Entra na fila de processos pesados: começa já ou quando o anterior terminar.
  const options = { only_missing: !ids, ...bpmRanges[range], ids: ids ?? null, exclude_bpm: exclude, favorite_bpm: [...bpmPref.favorites] };
  try {
    await enqueue('bpm', async () => {
      lib.bpmJob = { done: 0, total: 0 };
      try {
        await ipc.bpmStart(options);
      } catch (e) {
        lib.bpmJob = null;
        throw e;
      }
    });
  } catch (e) {
    fail(e);
  }
}

export function onBpmProgress(done: number, total: number): void {
  lib.bpmJob = { done, total };
}

export async function onBpmDone(analyzed: number, failed: number): Promise<void> {
  lib.bpmJob = null;
  for (const fn of bpmDoneListeners) fn();
  await refreshSidebar();
  toast(failed ? t('bpm-done-failed', { analyzed, failed }) : t('bpm-done', { analyzed }));
}

/**
 * Liga, uma única vez e logo na abertura do app, os avisos de fim das análises de BPM, tom e
 * energia. Antes só a Biblioteca (e o Garimpo) ouvia: se o DJ parasse a análise na tela de
 * Processamentos, o aviso se perdia e o botão da Biblioteca ficava "analisando" para sempre.
 */
let analysisEvents: Promise<void> | null = null;
export function startAnalysisEvents(): Promise<void> {
  analysisEvents ??= Promise.all([
    onBpmEvents({
      progress: (p) => onBpmProgress(p.done, p.total ?? 0),
      done: (d) => void onBpmDone(d.analyzed, d.failed),
      failed: () => void onBpmDone(0, 0),
    }),
    onKeyEvents({
      progress: (p) => onKeyProgress(p.done, p.total ?? 0),
      done: (d) => void onKeyDone(d.analyzed, d.failed),
      failed: () => void onKeyDone(0, 0),
    }),
    onEnergyEvents({
      progress: (p) => onEnergyProgress(p.done, p.total ?? 0),
      done: (d) => void onEnergyDone(d.analyzed, d.failed, d.action),
      failed: () => void onEnergyDone(0, 0, null),
    }),
  ])
    .then(() => undefined)
    .catch(() => undefined);
  return analysisEvents;
}

type Analysis = 'bpm' | 'key' | 'energy';

/**
 * Para uma análise. Se o backend diz que não havia nada rodando (o aviso de fim se perdeu ou a
 * análise já acabou), a interface se corrige na hora em vez de ficar "analisando".
 */
export async function cancelAnalysisJob(kind: Analysis): Promise<void> {
  const cancel = { bpm: ipc.bpmCancel, key: ipc.keyCancel, energy: ipc.energyCancel }[kind];
  let running = true;
  try {
    running = (await cancel()) !== false;
  } catch {
    return;
  }
  if (running) return;
  if (kind === 'bpm') lib.bpmJob = null;
  else if (kind === 'key') lib.keyJob = null;
  else lib.energyJob = null;
  finishJob(kind, 'canceled');
}

// ---- Tom (spec §13.3) ----

/** Sugestões de tom com confiança suficiente para aceitar em lote (mesmo limite do BPM). */
export const highConfidenceKeys = (): PendingSuggestion[] =>
  lib.keySuggestions.filter((s) => s.confidence >= bpmPref.confidence);

export const keySuggestionFor = (trackId: number): PendingSuggestion | undefined =>
  lib.keySuggestions.find((s) => s.track_id === trackId);

/** Valor de uma sugestão de tom (`"8A"` em JSON → `8A`). */
export function keyValue(s: PendingSuggestion): string {
  try {
    return String(JSON.parse(s.value_json));
  } catch {
    return s.value_json;
  }
}

/** Analisa o tom das faixas sem tom (ou das escolhidas, reanalisando). */
export async function analyzeKey(ids?: number[]): Promise<void> {
  try {
    await enqueue('key', async () => {
      lib.keyJob = { done: 0, total: 0 };
      try {
        await ipc.keyStart({ only_missing: !ids, ids: ids ?? null });
      } catch (e) {
        lib.keyJob = null;
        throw e;
      }
    });
  } catch (e) {
    fail(e);
  }
}

export function onKeyProgress(done: number, total: number): void {
  lib.keyJob = { done, total };
}

export async function onKeyDone(analyzed: number, failed: number): Promise<void> {
  lib.keyJob = null;
  await refreshSidebar();
  toast(failed ? t('key-done-failed', { analyzed, failed }) : t('key-done', { analyzed }));
}

// ---- Loudness e energia (spec §13.3) ----

export const energySuggestionFor = (trackId: number): PendingSuggestion | undefined =>
  lib.energySuggestions.find((s) => s.track_id === trackId);

/** Mede loudness e sugere energia das faixas sem energia (ou das escolhidas, reanalisando). */
export async function analyzeEnergy(ids?: number[]): Promise<void> {
  try {
    await enqueue('energy', async () => {
      lib.energyJob = { done: 0, total: 0 };
      try {
        await ipc.energyStart({ only_missing: !ids, ids: ids ?? null });
      } catch (e) {
        lib.energyJob = null;
        throw e;
      }
    });
  } catch (e) {
    fail(e);
  }
}

export function onEnergyProgress(done: number, total: number): void {
  lib.energyJob = { done, total };
}

export async function onEnergyDone(analyzed: number, failed: number, action: number | null): Promise<void> {
  lib.energyJob = null;
  // Os LUFS entraram nas faixas: recarrega a tabela e oferece desfazer.
  if (action != null) await reload();
  await refreshSidebar();
  const msg = failed ? t('energy-done-failed', { analyzed, failed }) : t('energy-done', { analyzed });
  toast(msg, 'info', action != null ? { label: t('action-undo'), run: undo } : undefined);
}

// ---- Listas inteligentes (spec §10.1) ----

/** O filtro atual da Biblioteca, sem paginação, como a lista inteligente o guarda. */
export function currentFilter(): string {
  const { view, genre, folder, genres, artists, ratings, bpm_ranges, keys, energy, search, sort, descending } = lib.query;
  return JSON.stringify({ view, genre, folder, genres, artists, ratings, bpm_ranges, keys, energy, search: search.trim(), sort, descending });
}

/** Há algum filtro para salvar? (Todas, sem busca, não é uma lista.) */
export function hasFilter(): boolean {
  const q = lib.query;
  return (
    q.view !== 'all' ||
    q.genre != null ||
    q.folder != null ||
    q.search.trim() !== '' ||
    !!q.genres?.length ||
    !!q.artists?.length ||
    !!q.ratings?.length ||
    !!q.bpm_ranges?.length ||
    !!q.keys?.length ||
    !!q.energy
  );
}

/** Liga, troca ou limpa filtros do painel (`undefined` num campo o limpa) e recarrega a lista. */
export function setFilters(patch: Partial<FilterFields>): void {
  const q = lib.query;
  if ('bpm_ranges' in patch) q.bpm_ranges = patch.bpm_ranges ?? [];
  if ('keys' in patch) q.keys = patch.keys ?? [];
  if ('energy' in patch) q.energy = patch.energy ?? null;
  if ('ratings' in patch) q.ratings = patch.ratings ?? [];
  if ('genres' in patch) q.genres = patch.genres ?? [];
  clearSelection();
  void reload();
}

/** Tira todos os filtros do painel. */
export function clearFilters(): void {
  setFilters({ bpm_ranges: [], keys: [], energy: null, ratings: [], genres: [] });
}

/** Abre a lista: o filtro dela vira o filtro da Biblioteca. */
export function openSmart(list: SmartList): void {
  let saved: Partial<TrackQuery> = {};
  try {
    saved = JSON.parse(list.query) as Partial<TrackQuery>;
  } catch {
    // Filtro estragado: abre "Todas".
  }
  lib.query = {
    view: 'all',
    genre: null,
    folder: null,
    search: '',
    sort: 'artist',
    descending: false,
    genres: [],
    artists: [],
    ratings: [],
    bpm_ranges: [],
    keys: [],
    energy: null,
    ...saved,
    offset: 0,
    limit: PAGE,
  };
  lib.activeSmart = list.id;
  clearSelection();
  void reload();
}

/** O filtro atual mudou desde que a lista foi aberta? */
export function smartChanged(): boolean {
  const l = lib.smartLists.find((x) => x.id === lib.activeSmart);
  return !!l && normalizeFilter(l.query) !== normalizeFilter(currentFilter());
}

function normalizeFilter(json: string): string {
  try {
    const o = JSON.parse(json) as Record<string, unknown>;
    // Campos vazios e ausentes são o mesmo filtro.
    const clean = Object.fromEntries(
      Object.entries(o)
        .filter(([, v]) => v != null && v !== '' && !(Array.isArray(v) && !v.length))
        .sort(([a], [b]) => a.localeCompare(b)),
    );
    return JSON.stringify(clean);
  } catch {
    return json;
  }
}

async function smartAction(run: () => Promise<ChangeResult>): Promise<boolean> {
  try {
    const res = await run();
    if (res.action) {
      afterChange(res);
      toast(describe(res), 'info', { label: t('action-undo'), run: undo });
    }
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

/** Salva o filtro atual como lista inteligente e a deixa aberta. */
export async function createSmart(name: string): Promise<void> {
  try {
    const res = await ipc.smartCreate(name, currentFilter());
    afterChange(res);
    lib.activeSmart = res.id;
    toast(describe(res), 'info', { label: t('action-undo'), run: undo });
  } catch (e) {
    fail(e);
  }
}

export const renameSmart = (id: number, name: string): Promise<boolean> =>
  smartAction(() => ipc.smartUpdate(id, name, null));

/** Troca o filtro da lista aberta pelo filtro atual. */
export const saveSmartFilter = (id: number): Promise<boolean> =>
  smartAction(() => ipc.smartUpdate(id, null, currentFilter()));

export async function deleteSmart(id: number): Promise<void> {
  if (await smartAction(() => ipc.smartDelete(id))) {
    if (lib.activeSmart === id) setView('all');
  }
}

// ---- Playlists manuais (spec §10) ----

/** Tira a playlist do filtro (a ordem "da playlist" não existe fora dela). */
function closePlaylist(): void {
  lib.query.playlist = null;
  if (lib.query.sort === 'position') lib.query.sort = 'artist';
}

/** Abre a playlist: só as faixas dela, na ordem dela. */
export function openPlaylist(id: number): void {
  lib.activeSmart = null;
  lib.query = {
    view: 'all',
    genre: null,
    folder: null,
    playlist: id,
    search: '',
    sort: 'position',
    descending: false,
    offset: 0,
    limit: PAGE,
  };
  clearSelection();
  void reload();
}

/** A ordem da playlist está valendo (dá para reordenar arrastando)? */
export const inManualOrder = (): boolean =>
  lib.query.playlist != null && lib.query.sort === 'position' && !lib.query.descending && !lib.query.search.trim();

export const playlistName = (id: number): string => lib.playlists.find((p) => p.id === id)?.name ?? '';

async function playlistAction(run: () => Promise<ChangeResult>): Promise<boolean> {
  try {
    const res = await run();
    if (res.action) {
      afterChange(res);
      toast(describe(res), 'info', { label: t('action-undo'), run: undo });
    }
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

/** Cria uma playlist (ou pasta) e, se vierem faixas, já as põe dentro. Devolve o id. */
export async function createPlaylist(
  name: string,
  parentId: number | null,
  isFolder = false,
  trackIds: number[] = [],
): Promise<number | null> {
  try {
    const res = await ipc.playlistCreate(name, parentId, isFolder);
    afterChange(res);
    if (trackIds.length) {
      const added = await ipc.playlistAddTracks(res.id, trackIds);
      afterChange(added);
      toast(describe(added), 'info', { label: t('action-undo'), run: undo });
    } else {
      toast(describe(res), 'info', { label: t('action-undo'), run: undo });
    }
    return res.id;
  } catch (e) {
    fail(e);
    return null;
  }
}

export const renamePlaylist = (id: number, name: string): Promise<boolean> =>
  playlistAction(() => ipc.playlistRename(id, name));

export const movePlaylist = (id: number, parentId: number | null): Promise<boolean> =>
  playlistAction(() => ipc.playlistMove(id, parentId));

export async function deletePlaylist(id: number): Promise<void> {
  if (await playlistAction(() => ipc.playlistDelete(id))) {
    if (lib.query.playlist === id) setView('all');
  }
}

export const addToPlaylist = (id: number, trackIds: number[]): Promise<boolean> =>
  playlistAction(() => ipc.playlistAddTracks(id, trackIds));

export const removeFromPlaylist = (id: number, trackIds: number[]): Promise<boolean> =>
  playlistAction(() => ipc.playlistRemoveTracks(id, trackIds));

export const moveInPlaylist = (id: number, trackIds: number[], to: number): Promise<boolean> =>
  playlistAction(() => ipc.playlistMoveTracks(id, trackIds, to));

/** Pedido da tabela/menu para criar uma playlist já com estas faixas (a lateral abre o campo de nome). */
export const playlistRequest = $state<{ tracks: number[] | null }>({ tracks: null });

/** Faixas sendo arrastadas da tabela (para soltar numa playlist da lateral ou reordenar). */
export const drag = $state<{ ids: number[] }>({ ids: [] });

// ---- Sugestão de gênero (spec §13.3) ----

export const genreSuggestionFor = (trackId: number): PendingSuggestion | undefined =>
  lib.genreSuggestions.find((s) => s.track_id === trackId);

/** O gênero da faixa ensina o módulo? Só o que o DJ confirmou (spec §11.2.2). */
export const genreConfirmed = (r: Pick<TrackRow, 'genre' | 'genre_state'>): boolean =>
  !!r.genre && r.genre_state === 'confirmed';

/** Gênero que ainda espera o aval do DJ (do arquivo, aceito em lote ou duvidoso). */
export const genreUnconfirmed = (r: Pick<TrackRow, 'genre' | 'genre_state'>): boolean =>
  !!r.genre && r.genre_state !== 'confirmed';

/** Aplica a mudança de estado; no Garimpo (`quiet`) não avisa, como as outras decisões de lá. */
async function genreStateChange(run: () => Promise<ChangeResult>, quiet: boolean): Promise<void> {
  try {
    const res = await run();
    if (!res.action) return;
    afterChange(res);
    if (!quiet) toast(describe(res), 'info', { label: t('action-undo'), run: undo });
  } catch (e) {
    fail(e);
  }
}

/** "Está certo": confirma o gênero atual (passa a ensinar o módulo). Desfazível. */
export const confirmGenres = (ids: number[], origin?: 'garimpo'): Promise<void> =>
  ids.length
    ? genreStateChange(() => ipc.genreConfirm(ids, origin, origin ?? 'biblioteca'), origin === 'garimpo')
    : Promise.resolve();

/** "Errado / amplo demais": o gênero fica duvidoso e deixa de ensinar o módulo. Desfazível. */
export const doubtGenres = (ids: number[], origin?: 'garimpo'): Promise<void> =>
  ids.length
    ? genreStateChange(() => ipc.genreDoubt(ids, origin, origin ?? 'biblioteca'), origin === 'garimpo')
    : Promise.resolve();

/** "Tirar do treino": o gênero continua, mas deixa de ser confirmado (spec §11.2.3). Desfazível. */
export const untrainGenres = (ids: number[]): Promise<void> =>
  ids.length ? genreStateChange(() => ipc.genreUntrain(ids), false) : Promise.resolve();

/** "Esquecer o treino deste gênero": as confirmadas nele voltam a "do arquivo". Desfazível. */
export const forgetGenreTraining = (genre: number): Promise<void> => genreStateChange(() => ipc.genreForget(genre), false);

export const highConfidenceGenres = (): PendingSuggestion[] =>
  lib.genreSuggestions.filter((s) => s.confidence >= bpmPref.confidence);

/** Valor de texto de uma sugestão (`"House"` em JSON → `House`). */
export const suggestionText = keyValue;

/** Os gêneros mais prováveis de uma sugestão de gênero (palpite e alternativas), do maior para o menor. */
export const genreChoices = (s: PendingSuggestion, max = 3): { name: string; confidence: number }[] =>
  pureChoices(suggestionText(s), s.confidence, s.alternatives_json, max);

/** Alternativas de uma sugestão de texto (tom, gênero), do JSON `[[valor, confiança], …]`. */
export function textAlternatives(s: PendingSuggestion, min = 0.15): string[] {
  if (!s.alternatives_json) return [];
  try {
    return (JSON.parse(s.alternatives_json) as [string, number][]).filter(([, c]) => c >= min).map(([v]) => v);
  } catch {
    return [];
  }
}

/** Refaz as sugestões de gênero com o que o DJ já classificou. */
export async function suggestGenres(): Promise<void> {
  lib.genreBusy = true;
  try {
    const r = await ipc.genreSuggest();
    await refreshSidebar();
    if (r.not_enough) toast(t('genre-sug-not-enough'), 'info');
    else
      toast(
        t('genre-sug-done', { count: r.suggested, learned: r.learned, accuracy: Math.round(r.accuracy * 100) }) +
          (r.swaps ? ' ' + t('genre-sug-swaps', { count: r.swaps }) : '') +
          (r.not_analyzed ? ' ' + t('genre-sug-not-analyzed', { count: r.not_analyzed }) : ''),
      );
  } catch (e) {
    fail(e);
  } finally {
    lib.genreBusy = false;
  }
}

/** Aceita sugestões (aplica o valor) numa ação desfazível. `value` troca o valor sugerido.
 *  `confirm`: o DJ olhou a faixa ao aceitar, então o gênero sugerido já nasce confirmado
 *  (em lote fica "sem revisão" até ele confirmar). */
export async function acceptSuggestions(ids: number[], value?: string, confirm = false): Promise<void> {
  if (!ids.length) return;
  try {
    const res = await ipc.suggestionsAccept(ids, value, confirm);
    if (res.action) {
      afterChange(res);
      toast(describe(res), 'info', { label: t('action-undo'), run: undo });
    } else {
      await refreshSidebar();
    }
  } catch (e) {
    fail(e);
  }
}

/** Recusa sugestões numa ação do histórico: o aviso traz "Desfazer" e as sugestões voltam. */
export async function rejectSuggestions(ids: number[]): Promise<void> {
  if (!ids.length) return;
  try {
    const res = await ipc.suggestionsReject(ids);
    if (res.action) {
      afterChange(res);
      toast(describe(res), 'info', { label: t('action-undo'), run: undo });
    } else {
      await refreshSidebar();
    }
  } catch (e) {
    fail(e);
  }
}

// ---- Capa (spec §10.5) ----

/** URL da miniatura da capa, ou `null` se a faixa não tem capa. */
export function coverUrl(hash: string | null): string | null {
  return hash && lib.artworkDir ? artworkThumbUrl(lib.artworkDir, hash) : null;
}

export function setArtworkNormalize(on: boolean): void {
  lib.artworkNormalize = on;
  localStorage.setItem('djpro.artworkNormalize', on ? '1' : '0');
}

/** Aplica a imagem (id do cache) como capa das faixas; `null` remove. Uma ação no histórico. */
export async function setArtwork(artworkId: number | null, ids: number[]): Promise<void> {
  await applyEdits([{ field: 'artwork', value: artworkId == null ? null : String(artworkId) }], ids);
}

/** Importa uma imagem por `load` e aplica nas faixas. Devolve `false` se não havia imagem. */
async function importAndApply(load: () => Promise<{ id: number } | null>, ids: number[]): Promise<boolean> {
  try {
    const art = await load();
    if (!art) return false;
    await setArtwork(art.id, ids);
    return true;
  } catch (e) {
    fail(e);
    return true;
  }
}

export function artworkFromFile(path: string, ids: number[]): Promise<boolean> {
  return importAndApply(() => ipc.artworkImportFile(path, lib.artworkNormalize), ids);
}

export function artworkFromBytes(bytes: Uint8Array, ids: number[]): Promise<boolean> {
  return importAndApply(() => ipc.artworkImportBytes(bytes, lib.artworkNormalize), ids);
}

/** Procura `cover.jpg`/`folder.jpg`… na pasta da primeira faixa e aplica em todas. */
export async function artworkFromFolder(ids: number[]): Promise<void> {
  const [first] = ids;
  if (first == null) return;
  const found = await importAndApply(() => ipc.artworkFromFolder(first, lib.artworkNormalize), ids);
  if (!found) toast(t('cover-folder-none'));
}

/** Normaliza as capas das faixas (JPEG quadrado até 800 px). */
export async function normalizeArtwork(ids: number[]): Promise<void> {
  try {
    const res = await ipc.artworkNormalize(ids);
    if (!res.action) return toast(t('cover-normalize-none'));
    afterChange(res);
    toast(describe(res));
  } catch (e) {
    fail(e);
  }
}

/** Fim da leitura das capas embutidas: as linhas visíveis ganham a capa. */
export function onArtworkRead(found: number): void {
  if (found > 0) void reload();
}
