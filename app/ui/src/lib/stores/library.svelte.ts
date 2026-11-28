/**
 * Estado da Biblioteca (spec §10): consulta, páginas carregadas para a tabela virtualizada,
 * seleção, gêneros, edição e desfazer/refazer (spec §4.4).
 */
import {
  ipc,
  isIpcError,
  type ActionSummary,
  type ChangeResult,
  type GenreResult,
  type Edit,
  type GenreCount,
  type LibraryStats,
  type WriteReport,
  type SortColumn,
  type TrackQuery,
  type TrackRow,
  type View,
} from '../ipc';
import { t, tError } from '../i18n';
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
  stats: LibraryStats | null;
  canUndo: boolean;
  canRedo: boolean;
  /** Faixas com alterações ainda não gravadas nos arquivos. */
  pending: number;
  /** Gravar sozinho depois de alguns segundos sem editar (spec §10.6). */
  autoWrite: boolean;
  writing: boolean;
  loading: boolean;
}>({
  query: { view: 'all', genre: null, search: '', sort: 'artist', descending: false, offset: 0, limit: PAGE },
  total: 0,
  pages: {},
  selected: {},
  anchor: null,
  genres: [],
  stats: null,
  canUndo: false,
  canRedo: false,
  pending: 0,
  autoWrite: localStorage.getItem('djpro.autoWrite') === '1',
  writing: false,
  loading: false,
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
    const [genres, stats, hist, pending] = await Promise.all([
      ipc.genresList(),
      ipc.libraryStats(),
      ipc.historyState(),
      ipc.tagsPending(),
    ]);
    lib.genres = genres;
    lib.stats = stats;
    lib.canUndo = hist.can_undo;
    lib.canRedo = hist.can_redo;
    lib.pending = pending;
  } catch (e) {
    fail(e);
  }
}

export async function initLibrary(): Promise<void> {
  await Promise.all([reload(), refreshSidebar()]);
}

export function setView(view: View, genre: number | null = null): void {
  lib.query.view = view;
  lib.query.genre = genre;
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

/** Seleciona todas as linhas já carregadas (Ctrl+A). */
export function selectAllLoaded(): void {
  const next: Record<number, TrackRow> = {};
  for (const page of Object.values(lib.pages)) for (const r of page) next[r.id] = r;
  lib.selected = next;
}

// ---- Edição e histórico ----

/** Substitui as linhas alteradas nas páginas carregadas e na seleção. */
function patchRows(rows: TrackRow[]): void {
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

function afterChange(res: ChangeResult): void {
  patchRows(res.rows);
  // Restaurar/remover arquivos muda quais faixas existem: recarrega a tabela.
  if (res.action?.description_key.startsWith('history-dup')) void reload();
  lib.canUndo = res.can_undo;
  lib.canRedo = res.can_redo;
  void refreshSidebar().then(scheduleAutoWrite);
}

export async function applyEdits(edits: Edit[], ids = Object.keys(lib.selected).map(Number)): Promise<void> {
  if (!ids.length) return;
  try {
    afterChange(await ipc.tracksUpdate(ids, edits, undefined, 'biblioteca'));
  } catch (e) {
    fail(e);
  }
}

export async function undo(): Promise<void> {
  try {
    const res = await ipc.historyUndo();
    if (!res.action) return toast(t('history-nothing-undo'));
    afterChange(res);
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
    toast(t('history-redone', { what: describe(res) }), 'info', { label: t('action-undo'), run: undo });
  } catch (e) {
    fail(e);
  }
}

export { describe as describeChange };

// ---- Gravação nas tags dos arquivos (spec §10.6) ----

export function setAutoWrite(on: boolean): void {
  lib.autoWrite = on;
  localStorage.setItem('djpro.autoWrite', on ? '1' : '0');
  if (on && lib.pending > 0) scheduleAutoWrite();
  else clearTimeout(autoTimer);
}

/** Grava as tags das faixas selecionadas (`ids`) ou de todas as pendentes. */
export async function writeTags(ids?: number[]): Promise<void> {
  if (lib.writing) return;
  clearTimeout(autoTimer);
  lib.writing = true;
  try {
    const report: WriteReport = await ipc.tagsWrite(ids);
    patchRows(report.rows);
    lib.pending = report.pending;
    void refreshSidebar();
    if (report.failed.length) {
      toast(t('tags-write-failed', { count: report.failed.length }), 'error');
    } else if (report.written + report.unchanged > 0) {
      toast(t('tags-written', { count: report.written + report.unchanged }));
    }
  } catch (e) {
    fail(e);
  } finally {
    lib.writing = false;
  }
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
