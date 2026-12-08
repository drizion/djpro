/**
 * Garimpo (spec §12): triagem rápida, uma faixa por vez. Cada decisão é uma edição comum
 * (origem "garimpo") e entra no histórico, então Ctrl+Z desfaz como em qualquer lugar.
 */
import { ipc, type FolderFilter, type TrackQuery, type TrackRow } from '../ipc';
import { shuffled } from '../shuffle';
import {
  acceptSuggestions,
  analyzeBpm,
  bpmPref,
  bpmRanges,
  genreSuggestionFor,
  reanalyzeBpm,
  refreshAutoSuggestions,
  refusedBpm,
  applyEdits,
  confirmGenres,
  doubtGenres,
  onRowsChanged,
  suggestionFor,
  suggestionText,
  undo,
  type BpmRange,
} from './library.svelte';
import { loadWaveform, pause, seek, togglePlay, wave } from './waveform.svelte';

export type Filter = 'no-genre' | 'genre-unconfirmed' | 'no-rating' | 'no-bpm' | 'all';
export const FILTERS: Filter[] = ['no-genre', 'genre-unconfirmed', 'no-rating', 'no-bpm', 'all'];

/** Quantas faixas entram na fila de uma sessão (o resto vem numa sessão seguinte). */
const QUEUE_LIMIT = 2000;
const PAGE = 200;
/** Ponto de partida da prévia quando a faixa ainda não tem drop analisado (módulo de energia). */
const PREVIEW_START = 0.3;
const PREFETCH = 3;
/** Quantas faixas à frente já ganham sugestão de gênero e de BPM. */
const AHEAD = 3;
/** Depois da última escolha de gênero, espera isto antes de refazer o modelo (agrupa escolhas seguidas). */
const REFIT_DELAY_MS = 2500;

export type Decision = { id: number; kind: 'genre' | 'rating' | 'remove' | 'bpm'; value: string | null };

export const gar = $state({
  filter: 'no-genre' as Filter,
  queue: [] as TrackRow[],
  index: 0,
  loading: false,
  autoplay: localStorage.getItem('djpro.garimpo.autoplay') !== '0',
  /** Mostra também as faixas já marcadas para remover (por padrão ficam fora da fila). */
  showMarked: localStorage.getItem('djpro.garimpo.showMarked') === '1',
  /** Fila em ordem aleatória, para garimpar sem seguir a ordem da biblioteca. */
  shuffle: localStorage.getItem('djpro.garimpo.shuffle') === '1',
  /** Sugere gênero e BPM sozinho, da faixa atual e das próximas (spec §12). */
  autoSuggest: localStorage.getItem('djpro.garimpo.autoSuggest') !== '0',
  /** Refaz o treino do modelo depois de cada gênero escolhido (as próximas sugestões aprendem). */
  learn: localStorage.getItem('djpro.garimpo.learn') !== '0',
  /** Faixas cujas sugestões estão sendo preparadas agora (a tela mostra "analisando"). */
  preparing: [] as number[],
  decisions: [] as Decision[],
  visited: [] as number[],
  startedAt: 0,
  summary: false,
});

/** Filtros avançados da sessão, somados ao filtro principal. Dentro de cada grupo vale "ou". */
export type Refine = {
  genres: number[];
  artists: string[];
  bpm: [number, number][];
  ratings: number[];
  folder: FolderFilter | null;
};
export const refine = $state<Refine>({ genres: [], artists: [], bpm: [], ratings: [], folder: null });

/** Quantos filtros avançados estão ligados. */
export const refineCount = (): number =>
  refine.genres.length + refine.artists.length + refine.bpm.length + refine.ratings.length + (refine.folder ? 1 : 0);

function toggle<T>(list: T[], item: T, same: (a: T, b: T) => boolean = (a, b) => a === b): T[] {
  return list.some((x) => same(x, item)) ? list.filter((x) => !same(x, item)) : [...list, item];
}

/** Liga/desliga um item de um dos filtros e refaz a fila. */
export function toggleRefine(kind: 'genres' | 'artists' | 'bpm' | 'ratings', value: number | string | [number, number]): void {
  let adding = false;
  if (kind === 'genres') {
    adding = !refine.genres.includes(value as number);
    refine.genres = toggle(refine.genres, value as number);
  } else if (kind === 'artists') {
    refine.artists = toggle(refine.artists, value as string, (a, b) => a.toLowerCase() === b.toLowerCase());
  } else if (kind === 'ratings') {
    adding = !refine.ratings.includes(value as number);
    refine.ratings = toggle(refine.ratings, value as number);
  } else {
    const v = value as [number, number];
    adding = !refine.bpm.some((r) => r[0] === v[0] && r[1] === v[1]);
    refine.bpm = toggle(refine.bpm, v, (a, b) => a[0] === b[0] && a[1] === b[1]);
  }
  // Escolher um gênero (BPM, nota) contradiz o filtro principal "Sem gênero" (BPM, nota): ele sai.
  const conflicting: Record<string, Filter> = { genres: 'no-genre', bpm: 'no-bpm', ratings: 'no-rating' };
  void start(adding && conflicting[kind] === gar.filter ? 'all' : gar.filter);
}

/** Troca o filtro principal; escolher "Sem gênero" (BPM, nota) tira o filtro avançado que o contradiz. */
export function setFilter(filter: Filter): void {
  if (filter === 'no-genre') refine.genres = [];
  if (filter === 'no-bpm') refine.bpm = [];
  if (filter === 'no-rating') refine.ratings = [];
  void start(filter);
}

export function setRefineFolder(folder: FolderFilter | null): void {
  refine.folder = folder;
  void start();
}

export function clearRefine(): void {
  Object.assign(refine, { genres: [], artists: [], bpm: [], ratings: [], folder: null });
  void start();
}

export const current = (): TrackRow | undefined => gar.queue[gar.index];
export const nextRow = (): TrackRow | undefined => gar.queue[gar.index + 1];

function queryFor(filter: Filter, offset: number): TrackQuery {
  const base: Omit<TrackQuery, 'view' | 'search'> = {
    genre: null,
    folder: refine.folder,
    genres: [...refine.genres],
    artists: [...refine.artists],
    ratings: [...refine.ratings],
    bpm_ranges: refine.bpm.map(([a, b]) => [a, b] as [number, number]),
    sort: 'artist',
    descending: false,
    offset,
    limit: PAGE,
  };
  switch (filter) {
    case 'no-genre':
      return { ...base, view: 'no-genre', search: '' };
    case 'genre-unconfirmed':
      return { ...base, view: 'genre-unconfirmed', search: '' };
    case 'no-bpm':
      return { ...base, view: 'no-bpm', search: '' };
    case 'no-rating':
      return { ...base, view: 'all', search: 'sem:nota' };
    default:
      return { ...base, view: 'all', search: '' };
  }
}

// Linhas alteradas por edição ou desfazer entram na fila sem recarregar.
onRowsChanged((rows) => {
  const byId = new Map(rows.map((r) => [r.id, r]));
  gar.queue = gar.queue.map((r) => byId.get(r.id) ?? r);
});

/** Liga ou desliga o modo aleatório e refaz a fila (cada ativação sorteia uma ordem nova). */
export function setShuffle(on: boolean): void {
  gar.shuffle = on;
  localStorage.setItem('djpro.garimpo.shuffle', on ? '1' : '0');
  void start();
}

/** Começa uma sessão: tira uma foto da fila (decisões não mudam a ordem no meio do caminho). */
export async function start(filter: Filter = gar.filter): Promise<void> {
  gar.filter = filter;
  gar.loading = true;
  gar.decisions = [];
  gar.visited = [];
  gar.summary = false;
  gar.startedAt = Date.now();
  const queue: TrackRow[] = [];
  try {
    for (let offset = 0; offset < QUEUE_LIMIT; offset += PAGE) {
      const page = await ipc.libraryQuery(queryFor(filter, offset));
      queue.push(...page.rows);
      if (queue.length >= page.total || !page.rows.length) break;
    }
  } finally {
    gar.loading = false;
  }
  // As marcadas para remover já foram decididas: ficam de fora, a não ser que o usuário peça.
  // Marcar a faixa atual não a tira da fila no meio da sessão (a fila é uma foto).
  const visible = gar.showMarked ? queue : queue.filter((r) => !r.review);
  gar.queue = gar.shuffle ? shuffled(visible) : visible;
  gar.index = 0;
  if (gar.queue.length) await arrive(0);
}

/** Drop da faixa atual (ms), quando o módulo de energia já achou. */
let dropMs: number | null = null;

/** Ponto de prévia: o drop, se houver; senão 30% da faixa. */
function previewPoint(): number {
  const d = wave.data?.durationMs ?? 0;
  return dropMs != null && dropMs < d ? dropMs : d * PREVIEW_START;
}

/** Pré-carrega as próximas waveforms uma por vez (em paralelo travava a música em HD USB) e para se o usuário seguiu adiante. */
async function prefetchWaveforms(i: number): Promise<void> {
  for (const next of gar.queue.slice(i + 1, i + 1 + PREFETCH)) {
    if (gar.index !== i) return;
    await ipc.trackWaveform(next.id).catch(() => {});
  }
}

/** Chega numa faixa: carrega a waveform, toca a partir do ponto representativo e pré-carrega as próximas. */
async function arrive(i: number): Promise<void> {
  gar.index = i;
  const row = gar.queue[i];
  if (!row) return;
  schedulePrep();
  if (!gar.visited.includes(row.id)) gar.visited.push(row.id);
  pause();
  dropMs = null;
  const [, drop] = await Promise.all([loadWaveform(row.id), ipc.trackDrop(row.id).catch(() => null)]);
  if (current()?.id === row.id) dropMs = drop;
  void prefetchWaveforms(i);
  // Se o usuário já seguiu adiante enquanto carregava, não toca esta.
  if (gar.autoplay && wave.data && current()?.id === row.id) {
    seek(previewPoint());
    await togglePlay();
  }
}

export function next(): void {
  if (gar.index < gar.queue.length - 1) void arrive(gar.index + 1);
  else gar.summary = true;
}

export function prev(): void {
  if (gar.index > 0) void arrive(gar.index - 1);
}

export function setAutoplay(on: boolean): void {
  gar.autoplay = on;
  localStorage.setItem('djpro.garimpo.autoplay', on ? '1' : '0');
}

/** Mostra ou oculta as marcadas para remover e refaz a fila. */
export function setShowMarked(on: boolean): void {
  gar.showMarked = on;
  localStorage.setItem('djpro.garimpo.showMarked', on ? '1' : '0');
  void start();
}

let refitTimer: ReturnType<typeof setTimeout> | undefined;

/** Liga/desliga o treino do modelo com as escolhas de gênero feitas aqui. */
export function setLearn(on: boolean): void {
  gar.learn = on;
  localStorage.setItem('djpro.garimpo.learn', on ? '1' : '0');
  if (!on) clearTimeout(refitTimer);
}

function record(d: Decision): void {
  gar.decisions.push(d);
  // O gênero escolhido já vale como confirmado. Com "treinar" ligado, o modelo é refeito em
  // segundo plano logo depois (várias escolhas seguidas viram um treino só), e as próximas
  // sugestões já refletem o que o DJ acabou de ensinar.
  if (d.kind === 'genre' && gar.learn) {
    clearTimeout(refitTimer);
    refitTimer = setTimeout(() => {
      void ipc
        .genreModelRefresh()
        .then(() => schedulePrep())
        .catch((e: unknown) => console.error(e));
    }, REFIT_DELAY_MS);
  }
}

// ---- Sugestões automáticas: gênero e BPM da faixa atual e das próximas ----

let bpmRange: BpmRange = 'default';
/** Faixa de BPM escolhida na tela, usada nas sugestões automáticas. */
export function setPrepRange(range: BpmRange): void {
  bpmRange = range;
}

/** Faixas sem BPM já tentadas: se o áudio não rendeu sugestão, não insiste a cada chegada. */
const bpmTried = new Set<number>();
let pumping = false;
let again = false;

export function setAutoSuggest(on: boolean): void {
  gar.autoSuggest = on;
  localStorage.setItem('djpro.garimpo.autoSuggest', on ? '1' : '0');
  if (on) schedulePrep();
}

/** Pede o preparo da janela atual; se já há um em andamento, refaz quando ele acabar. */
export function schedulePrep(): void {
  if (!gar.autoSuggest) return;
  if (pumping) {
    again = true;
    return;
  }
  pumping = true;
  void (async () => {
    try {
      do {
        again = false;
        const from = gar.index;
        // A faixa atual vai sozinha primeiro, para a sugestão dela não esperar as outras.
        await prepare(gar.queue.slice(from, from + 1));
        await prepare(gar.queue.slice(from + 1, from + 1 + AHEAD));
      } while (again);
    } finally {
      pumping = false;
    }
  })();
}

/** Sugere gênero (se não está confirmado) e BPM (se falta) para as faixas, sem aplicar nada. */
async function prepare(rows: TrackRow[]): Promise<void> {
  const genre = rows.filter((r) => !(r.genre && r.genre_state === 'confirmed')).map((r) => r.id);
  const bpm = rows.filter((r) => r.bpm == null && !bpmTried.has(r.id)).map((r) => r.id);
  if (!genre.length && !bpm.length) return;
  bpm.forEach((id) => bpmTried.add(id));
  const ids = [...new Set([...genre, ...bpm])];
  gar.preparing = [...gar.preparing, ...ids];
  try {
    const { min_bpm: min, max_bpm: max } = bpmRanges[bpmRange];
    await ipc.garimpoPrepare({
      genre,
      bpm: bpm.length ? { ids: bpm, min, max, favorites: [...bpmPref.favorites] } : null,
    });
    await refreshAutoSuggestions();
  } catch (e) {
    console.error(e);
  } finally {
    gar.preparing = gar.preparing.filter((id) => !ids.includes(id));
  }
}

/** Aceita a sugestão de gênero da faixa atual: o DJ olhou a faixa, então já nasce confirmado. */
export async function acceptGenreSuggestion(): Promise<void> {
  const row = current();
  const s = row ? genreSuggestionFor(row.id) : undefined;
  if (!row || !s) return;
  await acceptSuggestions([s.id], undefined, true);
  record({ id: row.id, kind: 'genre', value: suggestionText(s) });
}

export async function setGenre(name: string): Promise<void> {
  const row = current();
  const value = name.trim();
  if (!row || !value) return;
  // Escolher o gênero que a faixa já tem, mas ainda não confirmado, é dizer "está certo".
  if (row.genre?.toLowerCase() === value.toLowerCase() && row.genre_state !== 'confirmed') {
    await confirmGenres([row.id], 'garimpo');
  } else {
    await applyEdits([{ field: 'genre', value }], [row.id], 'garimpo');
  }
  record({ id: row.id, kind: 'genre', value });
}

/** "Está certo" para o gênero da faixa atual: passa a ensinar o módulo. */
export async function confirmGenre(): Promise<void> {
  const row = current();
  if (!row?.genre || row.genre_state === 'confirmed') return;
  await confirmGenres([row.id], 'garimpo');
  record({ id: row.id, kind: 'genre', value: row.genre });
}

/** "Errado / amplo demais": o gênero fica duvidoso, sem ensinar o módulo, até ser corrigido. */
export async function doubtGenre(): Promise<void> {
  const row = current();
  if (!row?.genre || row.genre_state === 'doubtful') return;
  await doubtGenres([row.id], 'garimpo');
}

export async function setRating(n: number): Promise<void> {
  const row = current();
  if (!row) return;
  await applyEdits([{ field: 'rating', value: String(n) }], [row.id], 'garimpo');
  record({ id: row.id, kind: 'rating', value: String(n) });
}

/** "Marcar para remover": não apaga nada, só põe na lista Para revisar. */
export async function toggleRemove(): Promise<void> {
  const row = current();
  if (!row) return;
  await applyEdits([{ field: 'review', value: row.review ? null : '1' }], [row.id], 'garimpo');
  record({ id: row.id, kind: 'remove', value: row.review ? null : '1' });
}

/** BPM digitado à mão para a faixa atual (vazio apaga). Valores inválidos são ignorados. */
export async function setBpm(text: string): Promise<void> {
  const row = current();
  const value = text.trim().replace(',', '.');
  if (!row || (value !== '' && !(Number(value) > 0 && Number(value) < 400))) return;
  if (value === (row.bpm != null ? row.bpm.toFixed(2) : '')) return;
  await applyEdits([{ field: 'bpm', value: value === '' ? null : value }], [row.id], 'garimpo');
  record({ id: row.id, kind: 'bpm', value: value === '' ? null : value });
}

/** Pede ao módulo de BPM que analise a faixa atual; o resultado chega como sugestão. */
export async function detectBpm(range: BpmRange = 'default'): Promise<void> {
  const row = current();
  if (row) await analyzeBpm(range, [row.id], refusedBpm.get(row.id) ?? []);
}

/** Reanalisa dizendo que a sugestão atual (e as já recusadas) não é o BPM da faixa. */
export async function redetectBpm(range: BpmRange = 'default'): Promise<void> {
  const row = current();
  if (!row) return;
  await reanalyzeBpm(row.id, range);
}

/** Aceita um BPM alternativo da sugestão (ex.: quando a confiança do principal é baixa). */
export async function acceptAlternative(value: number): Promise<void> {
  const row = current();
  const s = row ? suggestionFor(row.id) : undefined;
  if (!row || !s) return;
  await acceptSuggestions([s.id], String(value));
  record({ id: row.id, kind: 'bpm', value: String(value) });
}

/** Aceita a sugestão de BPM do módulo para esta faixa, se houver. */
export async function acceptSuggestion(): Promise<void> {
  const row = current();
  const s = row ? suggestionFor(row.id) : undefined;
  if (!row || !s) return;
  await acceptSuggestions([s.id]);
  record({ id: row.id, kind: 'bpm', value: s.value_json });
}

/** Desfaz a última decisão (e só ela: usa a pilha comum do histórico). */
export async function undoLast(): Promise<void> {
  gar.decisions.pop();
  await undo();
}

/** Pula ±8 compassos usando o BPM da faixa (120 se ainda não tem). */
export function jumpBars(direction: 1 | -1, bars = 8): void {
  const bpm = current()?.bpm ?? 120;
  seek(wave.position + direction * ((bars * 4 * 60) / bpm) * 1000);
}

export function jumpToStart(): void {
  seek(0);
}

export function jumpToPreview(): void {
  if (wave.data) seek(previewPoint());
}

export type Summary = {
  visited: number;
  genres: number;
  rated: number;
  removed: number;
  seconds: number;
  perTrack: number;
  byGenre: [string, number][];
  byStars: number[];
};

/** Resumo da sessão (spec §12.3): quantas faixas, tempo médio e distribuições. */
export function summarize(): Summary {
  const seconds = Math.round((Date.now() - gar.startedAt) / 1000);
  const count = (k: Decision['kind']) => new Set(gar.decisions.filter((d) => d.kind === k).map((d) => d.id)).size;
  const byGenre = new Map<string, number>();
  const lastGenre = new Map<number, string>();
  const lastStars = new Map<number, number>();
  for (const d of gar.decisions) {
    if (d.kind === 'genre' && d.value) lastGenre.set(d.id, d.value);
    if (d.kind === 'rating') lastStars.set(d.id, Number(d.value));
  }
  for (const g of lastGenre.values()) byGenre.set(g, (byGenre.get(g) ?? 0) + 1);
  const byStars = [0, 0, 0, 0, 0, 0];
  for (const s of lastStars.values()) byStars[s] = (byStars[s] ?? 0) + 1;
  return {
    visited: gar.visited.length,
    genres: lastGenre.size,
    rated: lastStars.size,
    removed: count('remove'),
    seconds,
    perTrack: gar.visited.length ? Math.round(seconds / gar.visited.length) : 0,
    byGenre: [...byGenre.entries()].sort((a, b) => b[1] - a[1]),
    byStars,
  };
}

export function leave(): void {
  pause();
}
