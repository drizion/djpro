/**
 * Biblioteca simulada para o modo `?mock`: faixas geradas, consulta com filtros parecidos com os
 * do backend e edição com desfazer/refazer em memória. Só para desenvolvimento.
 */
import { deletableEmpty } from '../genres';
import type {
  ActionSummary,
  ChangeResult,
  Edit,
  GenreCount,
  GenreState,
  Cue,
  CueResult,
  DupGroup,
  ExportConfig,
  ExportNode,
  ExportPreview,
  ExportProfile,
  ExportProfilePatch,
  DupMember,
  DupBulkDone,
  Duplicates,
  GenreGuess,
  GenreResult,
  ModelStatus,
  PendingSuggestion,
  ReviewDetail,
  ReviewOverview,
  TrainCard,
  GenreOdds,
  TrainItem,
  ResolveReport,
  HistoryEntry,
  PreviewRow,
  TrackPage,
  SourceFolders,
  TrackQuery,
  TrackRow,
  Artwork,
} from '../ipc';

const demo = globalThis.__DJPRO_DEMO__;

const GENRES: [string, string][] = demo
  ? demo.data.genres.map((g) => [g.name, g.color])
  : [
  ['House', '#7C5CFF'],
  ['Tech House', '#00C2A8'],
  ['Techno', '#FF4D5E'],
  ['Afro House', '#F2A93B'],
  ['Deep House', '#2E7CF6'],
  ['Funk', '#3DDC84'],
  ['Funk Bruxaria', '#B07CFF'],
  ['Funk Berimbau', '#F2A93B'],
  ['Funk Rítmado', '#2E7CF6'],
  ['Funk Techno', '#FF4D5E'],
  ['funk', '#5A6070'],
    ];
const dupGone = new Set<string>();
const cuesByTrack = new Map<number, Cue[]>();
let nextCue = 1;
const bpmSuggestions: PendingSuggestion[] = [];
const keySuggestions: PendingSuggestion[] = [];
const energySuggestions: PendingSuggestion[] = [];
const genreSuggestions: PendingSuggestion[] = [];
/** Drop (ms) das faixas já analisadas. */
const drops = new Map<number, number>();
const CAMELOT = ['1A', '2A', '3A', '4A', '5A', '6A', '7A', '8A', '9A', '10A', '11A', '12A', '1B', '2B', '3B', '4B', '5B', '6B', '7B', '8B', '9B', '10B', '11B', '12B'];
let nextSuggestion = 1;
const favorites = new Set(demo ? demo.data.genres.filter((g) => g.favorite).map((g) => g.id) : [1, 2, 3, 4, 5, 7, 8]);
/** Estilo → família (spec §11.2.4). */
const parents = new Map<number, number>();
const removedGenres = new Set<number>();
const aliases = new Map<number, string[]>();
const SONGS: [string, string][] = [
  ['Hypnotized', 'Purple Disco Machine'],
  ['Losing It', 'Fisher'],
  ['Jealous', 'Mochakk'],
  ['Sweet Disposition', 'John Summit'],
  ['Rumble', 'Skrillex, Fred again..'],
  ['Body Language', 'MK'],
  ['Cola', 'CamelPhat'],
  ['Move Your Body', 'Öwnboss, Sevek'],
  ['Drugs From Amsterdam', 'Mau P'],
  ['On My Knees', 'RÜFÜS DU SOL'],
  ['Pump The Brakes', 'Dom Dolla'],
  ['Lose Control', 'Meduza, Becky Hill'],
  ['Afraid', 'Black Coffee'],
  ['Tangerine', 'Rampa'],
  ['Groove Jet', 'Gorgon City'],
  ['Nightmoves', 'Rossi.'],
  ['Sorry', 'Joel Corry'],
  ['Hungry', 'Patrick Topping'],
];
const KEYS = ['1A', '2A', '3A', '4A', '5A', '6A', '7A', '8A', '9A', '10A', '11B', '6B', '8B'];
const FORMATS = ['mp3', 'wav', 'flac', 'aiff'];

function rand(seed: number): () => number {
  let s = seed;
  return () => ((s = (s * 16807) % 2147483647) - 1) / 2147483646;
}

const rnd = rand(42);
const tracks: TrackRow[] = demo ? demo.data.tracks.map((t) => ({ ...t, genre_state: t.genre_state ?? 'confirmed', energy: t.energy ?? null, lufs: t.lufs ?? null })) : Array.from({ length: 2847 }, (_, i) => {
  const [title, artist] = SONGS[i % SONGS.length] as [string, string];
  const g = rnd() < 0.32 ? null : (GENRES[Math.floor(rnd() * GENRES.length)] as [string, string]);
  const format = FORMATS[Math.floor(rnd() * FORMATS.length)] as string;
  return {
    id: i + 1,
    rel_path: `${g?.[0] ?? 'Sem gênero'}/${artist} - ${title} ${i}.${format}`,
    title: i < SONGS.length ? title : `${title} ${i}`,
    artist: rnd() < 0.02 ? null : artist,
    album: null,
    version: rnd() < 0.3 ? 'Extended Mix' : null,
    genre_id: g ? GENRES.indexOf(g) + 1 : null,
    genre: g?.[0] ?? null,
    genre_color: g?.[1] ?? null,
    // Parte já confirmada pelo DJ; o resto veio das tags (hollow na tabela, não treina o detector).
    genre_state: i % 3 === 0 ? 'confirmed' : 'file',
    rating: rnd() < 0.4 ? 0 : Math.ceil(rnd() * 5),
    bpm: rnd() < 0.7 ? null : 118 + Math.round(rnd() * 12),
    key: KEYS[Math.floor(rnd() * KEYS.length)] ?? null,
    year: 2015 + Math.floor(rnd() * 11),
    comment: null,
    duration_ms: 240_000 + Math.floor(rnd() * 200_000),
    format,
    bitrate: format === 'mp3' ? (rnd() < 0.1 ? 192 : 320) : 1411,
    status: 'ok',
    dirty: false,
    review: false,
    // Capas por "álbum" (12 imagens); algumas faixas sem capa.
    artwork: i % 5 === 3 ? null : `mock${(i % 12) + 1}`,
    // Metade já analisada (loudness e energia); o resto fica para o botão "Analisar energia".
    energy: i % 2 ? null : 3 + (i % 8),
    lufs: i % 2 ? null : -6 - (i % 9),
  };
});

/** Capas simuladas: id → hash (as 12 primeiras vêm "do escaneamento"). */
const artworks = new Map<number, string>(Array.from({ length: 12 }, (_, i) => [i + 1, `mock${i + 1}`]));
const artworkId = (hash: string): number => [...artworks].find(([, h]) => h === hash)?.[0] ?? 0;
function artworkDto(id: number): Artwork {
  const hash = artworks.get(id) ?? '';
  const normalized = hash.endsWith('n');
  return { id, hash, mime: normalized ? 'image/jpeg' : 'image/png', width: normalized ? 800 : 1400, height: normalized ? 800 : 1400 };
}

type Change = { id: number; field: Edit['field'] | 'smart' | 'playlist' | 'profile' | 'genre_state' | 'suggestion'; old: string | null; neu: string | null };

/** Perfis de exportação simulados: id → perfil. */
const profiles = new Map<number, ExportProfile>();
let nextProfile = 1;

function setProfile(id: number, v: string | null): void {
  if (v == null) profiles.delete(id);
  else profiles.set(id, JSON.parse(v) as ExportProfile);
}

/** O que já foi "copiado" para cada destino: caminho relativo → tamanho. */
const exportedAt = new Map<string, Map<string, number>>();

/** Listas inteligentes simuladas: id → { name, query }. */
const smart = new Map<number, { name: string; query: string }>();
let nextSmart = 1;

/** Aplica um valor de lista (`null` = não existe), como o desfazer do backend. */
function setSmart(id: number, v: string | null): void {
  if (v == null) smart.delete(id);
  else smart.set(id, JSON.parse(v) as { name: string; query: string });
}

/** Playlists manuais simuladas (e pastas): id → foto, como o histórico do backend guarda. */
type PlaylistSnap = { name: string; parent_id: number | null; is_folder: boolean; tracks: number[] };
const playlists = new Map<number, PlaylistSnap>();
let nextPlaylist = 1;

function setPlaylist(id: number, v: string | null): void {
  if (v == null) playlists.delete(id);
  else playlists.set(id, JSON.parse(v) as PlaylistSnap);
}

/** Aplica uma alteração registrada (faixa ou lista). */
/** Recusar/desfazer uma sugestão: `v` é a sugestão em JSON (pendente) ou `null` (recusada). */
function setSuggestion(id: number, v: string | null, listOf: (field: string) => PendingSuggestion[]): void {
  for (const list of [bpmSuggestions, keySuggestions, energySuggestions, genreSuggestions]) {
    const i = list.findIndex((s) => s.id === id);
    if (i >= 0) list.splice(i, 1);
  }
  if (v != null) {
    const s = JSON.parse(v) as PendingSuggestion;
    listOf(s.field).push(s);
  }
}

function applyChange(c: Change, v: string | null): void {
  if (c.field === 'suggestion') setSuggestion(c.id, v, (f) => (f === 'key' ? keySuggestions : f === 'energy' ? energySuggestions : f === 'genre' ? genreSuggestions : bpmSuggestions));
  else if (c.field === 'smart') setSmart(c.id, v);
  else if (c.field === 'playlist') setPlaylist(c.id, v);
  else if (c.field === 'profile') setProfile(c.id, v);
  else set(tracks[c.id - 1] as TrackRow, c.field, v);
}
type Action = ActionSummary & { changes: Change[]; undone: boolean; at: number };
const actions: Action[] = [];

function get(t: TrackRow, f: Edit['field'] | 'genre_state'): string | null {
  if (f === 'artwork') return t.artwork ? String(artworkId(t.artwork)) : null;
  const v = { genre: t.genre, key: t.key }[f as 'genre' | 'key'] ?? (t as Record<string, unknown>)[f];
  return v == null ? (f === 'rating' ? '0' : null) : String(v);
}

function set(t: TrackRow, f: Edit['field'] | 'genre_state', v: string | null): void {
  if (f === 'genre_state') {
    t.genre_state = (v ?? 'file') as GenreState;
    return;
  }
  if (f === 'review') {
    t.review = v === '1';
    return;
  }
  if (f === 'energy' || f === 'lufs') {
    // Dados de análise: não vão para as tags, então não deixam a faixa pendente.
    t[f] = v == null ? null : Number(v);
    return;
  }
  t.dirty = true;
  if (f === 'artwork') {
    t.artwork = v == null ? null : (artworks.get(Number(v)) ?? null);
    return;
  }
  if (f === 'genre') {
    const idx = GENRES.findIndex(([n]) => n.toLowerCase() === v?.toLowerCase());
    if (v && idx < 0) GENRES.push([v, '#8A90A0']);
    const g = v ? GENRES[idx < 0 ? GENRES.length - 1 : idx] : undefined;
    t.genre = g?.[0] ?? null;
    t.genre_color = g?.[1] ?? null;
    t.genre_id = g ? GENRES.indexOf(g) + 1 : null;
  } else if (f === 'rating') t.rating = Number(v ?? 0);
  else if (f === 'bpm' || f === 'year') (t as Record<string, unknown>)[f] = v == null ? null : Number(v);
  else (t as Record<string, unknown>)[f] = v;
}

function state(action: ActionSummary | null, ids: number[]): ChangeResult {
  const active = actions.filter((a) => !a.undone);
  const lastActive = active.at(-1)?.id ?? 0;
  return {
    action,
    rows: tracks.filter((t) => ids.includes(t.id)).map((t) => ({ ...t })),
    can_undo: active.length > 0,
    can_redo: actions.some((a) => a.undone && a.id > lastActive),
  };
}

let excluded = false;

// ---- Modelo de gênero simulado (Treinar e Revisar) ----
const MIN_PER_GENRE = 3;
/** Último treino: confirmadas que entraram, acerto estimado e gêneros que já podem ser palpitados. */
let model: { confirmed: number; accuracy: number; genres: string[] } | null = null;

const lower = (s: string | null | undefined): string => (s ?? '').toLowerCase();

function confirmedPer(): Map<string, number> {
  const per = new Map<string, number>();
  for (const t of tracks) if (t.genre && t.genre_state === 'confirmed') per.set(lower(t.genre), (per.get(lower(t.genre)) ?? 0) + 1);
  return per;
}

/** Gêneros que já têm confirmadas o bastante, na hora de treinar. */
function suggestable(): string[] {
  const per = confirmedPer();
  return GENRES.map(([n]) => n).filter((n) => (per.get(lower(n)) ?? 0) >= MIN_PER_GENRE);
}

function genreTally(): { id: number; name: string; color: string; confirmed: number; doubtful: number; favorite: boolean; parent: number | null }[] {
  return GENRES.map(([name, color], i) => {
    const own = tracks.filter((t) => t.status !== 'missing' && lower(t.genre) === lower(name));
    return {
      id: i + 1,
      name,
      color,
      total: own.length,
      confirmed: own.filter((t) => t.genre_state === 'confirmed').length,
      doubtful: own.filter((t) => t.genre_state === 'doubtful').length,
      favorite: favorites.has(i + 1),
      parent: parents.get(i + 1) ?? null,
    };
  })
    .filter((g) => !removedGenres.has(g.id) && g.total > 0)
    .map(({ total: _total, ...g }) => g);
}

/** Palpite do último treino para a faixa (determinístico, só para a interface ter o que mostrar). */
function guessFor(t: TrackRow): GenreGuess | null {
  const names = model?.genres ?? [];
  if (names.length < 2) return null;
  const others = (n: string | null): string[] => names.filter((x) => lower(x) !== lower(n));
  let genre: string;
  let confidence: number;
  if (t.genre && t.id % 4 === 0) {
    const pool = others(t.genre);
    genre = pool[t.id % pool.length] ?? names[0]!;
    confidence = 0.82 + (t.id % 3) * 0.04;
  } else {
    genre = t.genre && names.some((n) => lower(n) === lower(t.genre)) ? t.genre : names[t.id % names.length]!;
    confidence = 0.55 + (t.id % 5) * 0.08;
  }
  // Os próximos mais votados, do mais perto para o mais longe (como o app de verdade).
  const rest = others(genre);
  const alternatives = [0.25, 0.14, 0.07].flatMap((c, n): [string, number][] => {
    const name = rest[(t.id + n) % Math.max(1, rest.length)];
    return name && !(n > 0 && rest.length <= n) ? [[name, c]] : [];
  });
  const family = familyName(genre);
  const has_styles = styled(family);
  return {
    genre,
    confidence,
    alternatives,
    family,
    // Com estilos, a família é quase certa mesmo quando o estilo está dividido.
    family_confidence: has_styles ? Math.min(0.98, 0.88 + (t.id % 10) * 0.01) : confidence,
    has_styles,
  };
}

/** Nome da família de um gênero (ele mesmo, se não é estilo). */
function familyName(name: string): string {
  const id = GENRES.findIndex(([n]) => lower(n) === lower(name)) + 1;
  const p = parents.get(id);
  return p ? (GENRES[p - 1]?.[0] ?? name) : name;
}
/** A família tem estilos. */
function styled(family: string): boolean {
  const id = GENRES.findIndex(([n]) => lower(n) === lower(family)) + 1;
  return [...parents.values()].includes(id);
}

/** O palpite discorda do gênero atual com folga (a troca só é oferecida acima de 75%). */
const diverges = (t: TrackRow, g: GenreGuess): boolean => {
  if (!t.genre || lower(t.genre) === lower(g.genre)) return false;
  const own = familyName(t.genre);
  if (lower(own) !== lower(g.family)) return g.family_confidence >= 0.75;
  // Mesma família: quem só tem a família não diverge de um estilo dela (isso é refinar).
  return lower(t.genre) !== lower(own) && g.confidence >= 0.75;
};
/** Algumas faixas simuladas ficam sem o áudio analisado: o app não opina sobre elas. */
const analyzed = (t: TrackRow): boolean => t.id % 17 !== 0;
const diverging = (t: TrackRow): boolean => {
  const g = analyzed(t) ? guessFor(t) : null;
  return !!g && diverges(t, g);
};
/** Faixas do gênero ainda por confirmar. */
const pending = (name: string): TrackRow[] =>
  tracks.filter((t) => t.status !== 'missing' && lower(t.genre) === lower(name) && t.genre_state !== 'confirmed');

/** Vira `true` quando a análise do som simulada termina (antes disso "Parecidas" pede a análise). */
let timbreReady = false;

/** Ausentes dispensados (`missing_dismiss`). */
const dismissed = new Set<number>();

export const mockLibrary = {
  /** `?mock&missing=N`: marca as N últimas faixas como ausentes, para ver a lista "Ausentes". */
  seedMissing(n: number): void {
    for (const t of tracks.slice(-n)) t.status = 'missing';
  },
  missingCount(): number {
    return tracks.filter((t) => t.status === 'missing' && !dismissed.has(t.id)).length;
  },
  dismissMissing(ids: number[], on: boolean): ChangeResult {
    for (const id of ids) {
      if (on) dismissed.add(id);
      else dismissed.delete(id);
    }
    return state(null, ids);
  },

  /** Simula a pasta tirada do fluxo: some das telas, mas os dados continuam guardados. */
  setExcluded(on: boolean): void {
    excluded = on;
  },

  query(q: TrackQuery): TrackPage {
    if (excluded) return { total: 0, rows: [] };
    let list = tracks.filter((t) => (q.view === 'missing' ? t.status === 'missing' && !dismissed.has(t.id) : t.status !== 'missing'));
    if (q.view === 'no-genre') list = list.filter((t) => !t.genre);
    if (q.view === 'no-bpm') list = list.filter((t) => t.bpm == null);
    if (q.view === 'dirty') list = list.filter((t) => t.dirty);
    if (q.view === 'review') list = list.filter((t) => t.review);
    if (q.view === 'genre-unconfirmed') list = list.filter((t) => t.genre && t.genre_state !== 'confirmed');
    if (q.folder) {
      const prefix = q.folder.path ? `${q.folder.path}/` : '';
      list = list.filter((t) => t.rel_path.startsWith(prefix));
    }
    if (q.playlist != null) {
      const order = playlists.get(q.playlist)?.tracks ?? [];
      list = list.filter((t) => order.includes(t.id));
    }
    // Filtrar por uma família traz também as faixas dos estilos dela.
    const within = (id: number | null, wanted: number[]): boolean => id != null && (wanted.includes(id) || wanted.includes(parents.get(id) ?? -1));
    if (q.genres?.length) list = list.filter((t) => within(t.genre_id, q.genres ?? []));
    if (q.artists?.length) {
      const names = q.artists.map((a) => a.toLowerCase());
      list = list.filter((t) => t.artist != null && names.includes(t.artist.toLowerCase()));
    }
    if (q.ratings?.length) list = list.filter((t) => q.ratings?.includes(t.rating));
    if (q.bpm_ranges?.length) {
      list = list.filter((t) => t.bpm != null && q.bpm_ranges?.some(([a, b]) => t.bpm! >= Math.min(a, b) && t.bpm! <= Math.max(a, b)));
    }
    if (q.keys?.length) {
      const wanted = q.keys.map((k) => k.toLowerCase());
      list = list.filter((t) => t.key != null && wanted.includes(t.key.toLowerCase()));
    }
    if (q.energy) {
      const [lo, hi] = [Math.min(...q.energy), Math.max(...q.energy)];
      list = list.filter((t) => t.energy != null && t.energy >= lo && t.energy <= hi);
    }
    if (q.genre != null) list = list.filter((t) => within(t.genre_id, [q.genre as number]));
    for (const w of q.search.toLowerCase().split(/\s+/).filter(Boolean)) {
      const bpm = /^bpm:(\d+)-(\d+)$/.exec(w);
      if (bpm) list = list.filter((t) => t.bpm != null && t.bpm >= Number(bpm[1]) && t.bpm <= Number(bpm[2]));
      else if (w === 'sem:genero') list = list.filter((t) => !t.genre);
      else if (w === 'sem:nota') list = list.filter((t) => t.rating === 0);
      else if (w === 'sem:capa') list = list.filter((t) => !t.artwork);
      else list = list.filter((t) => `${t.title} ${t.artist}`.toLowerCase().includes(w));
    }
    const key = (t: TrackRow): string | number | null =>
      ({
        artist: t.artist?.toLowerCase(),
        title: t.title?.toLowerCase(),
        genre: t.genre?.toLowerCase(),
        bpm: t.bpm,
        key: t.key,
        energy: t.energy,
        rating: t.rating,
        duration: t.duration_ms,
        format: t.format,
        added: t.id,
        position: null,
      })[q.sort] ?? null;
    const byPosition = q.sort === 'position' && q.playlist != null ? (playlists.get(q.playlist)?.tracks ?? []) : null;
    list = [...list].sort((a, b) => {
      if (byPosition) return (byPosition.indexOf(a.id) - byPosition.indexOf(b.id)) * (q.descending ? -1 : 1);
      const [x, y] = [key(a), key(b)];
      if (x == null || y == null) return x == null ? (y == null ? 0 : 1) : -1;
      const c = x < y ? -1 : x > y ? 1 : 0;
      return q.descending ? -c : c;
    });
    return { total: list.length, rows: list.slice(q.offset, q.offset + (q.limit || 200)).map((t) => ({ ...t })) };
  },

  /** Registra uma imagem nova (escolher/colar/da pasta). */
  artworkAdd(normalize: boolean): Artwork {
    const id = artworks.size + 1;
    artworks.set(id, `mock${id}${normalize ? 'n' : ''}`);
    return artworkDto(id);
  },

  artworkInfo(track: number): Artwork | null {
    const t = tracks.find((x) => x.id === track);
    return t?.artwork ? artworkDto(artworkId(t.artwork)) : null;
  },

  /** Normaliza: cada capa não normalizada vira uma imagem nova "n". */
  artworkNormalize(ids: number[]): ChangeResult {
    const made = new Map<string, number>();
    const items: [number, Edit[]][] = [];
    for (const t of tracks.filter((x) => ids.includes(x.id) && x.artwork && !x.artwork.endsWith('n'))) {
      const hash = t.artwork as string;
      if (!made.has(hash)) made.set(hash, mockLibrary.artworkAdd(true).id);
      items.push([t.id, [{ field: 'artwork', value: String(made.get(hash)) }]]);
    }
    return mockLibrary.applyEach(items, 'history-artwork-normalize');
  },

  /** Números da biblioteca simulada (usados quando a demonstração real está ligada). */
  demoStats(): { total: number; missing_genre: number; missing_bpm: number; by_format: [string, number][] } {
    const live = tracks.filter((t) => t.status !== 'missing');
    const fmt = new Map<string, number>();
    for (const t of live) fmt.set(t.format, (fmt.get(t.format) ?? 0) + 1);
    return {
      total: live.length,
      missing_genre: live.filter((t) => !t.genre).length,
      missing_bpm: live.filter((t) => t.bpm == null).length,
      by_format: [...fmt].sort((a, b) => b[1] - a[1]),
    };
  },

  commonBpms(limit: number): { bpm: number; tracks: number }[] {
    const counts = new Map<number, number>();
    for (const t of tracks) if (t.bpm != null && t.status !== 'missing') counts.set(Math.round(t.bpm), (counts.get(Math.round(t.bpm)) ?? 0) + 1);
    return [...counts].sort((a, b) => b[1] - a[1] || a[0] - b[0]).slice(0, limit).map(([bpm, n]) => ({ bpm, tracks: n }));
  },

  artists(search: string, limit: number): { name: string; tracks: number }[] {
    const counts = new Map<string, number>();
    for (const t of tracks) if (t.artist && t.status !== 'missing') counts.set(t.artist, (counts.get(t.artist) ?? 0) + 1);
    const q = search.trim().toLowerCase();
    return [...counts]
      .filter(([n]) => n.toLowerCase().includes(q))
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .slice(0, limit)
      .map(([name, n]) => ({ name, tracks: n }));
  },

  folders(): SourceFolders[] {
    if (excluded) return [];
    const live = tracks.filter((t) => t.status !== 'missing');
    const counts = new Map<string, number>();
    for (const t of live) {
      const parts = t.rel_path.split('/').slice(0, -1);
      for (let i = 1; i <= parts.length; i++) {
        const p = parts.slice(0, i).join('/');
        counts.set(p, (counts.get(p) ?? 0) + 1);
      }
    }
    const folders = [...counts].sort(([a], [b]) => a.localeCompare(b)).map(([path, n]) => ({ path, tracks: n }));
    return [{ id: 1, root_path: 'D:/Musicas', tracks: live.length, folders }];
  },

  genres(): GenreCount[] {
    return GENRES.flatMap(([name, color], i) =>
      removedGenres.has(i + 1)
        ? []
        : [
            {
              id: i + 1,
              name,
              color,
              parent: parents.get(i + 1) ?? null,
              favorite: favorites.has(i + 1),
              sort_order: i,
              tracks: tracks.filter((t) => t.genre_id === i + 1).length,
              aliases: aliases.get(i + 1) ?? [],
            },
          ],
    );
  },

  /**
   * Operações de gênero simuladas. Mexem em gêneros e faixas, mas **não** entram no desfazer
   * (o backend real entra); servem para exercitar a tela.
   */
  genreOp(op: string, a: Record<string, unknown>): GenreResult {
    const id = Number(a.id ?? a.from);
    const name = String(a.name ?? '');
    let key = 'history-genre-' + op;
    let args: Record<string, string> = {};
    const nameOf = (g: number) => GENRES[g - 1]?.[0] ?? '';
    if (op === 'create') {
      if (GENRES.some(([n]) => n.toLowerCase() === name.trim().toLowerCase())) throw { code: 'invalid-value', detail: name };
      GENRES.push([name.trim(), String(a.color ?? '#8A90A0')]);
      args = { name };
    } else if (op === 'rename') {
      const taken = GENRES.some(([n], i) => i + 1 !== id && !removedGenres.has(i + 1) && n.toLowerCase() === name.trim().toLowerCase());
      if (taken) throw { code: 'invalid-value', detail: name };
      args = { from: nameOf(id), to: name };
      (GENRES[id - 1] as [string, string])[0] = name.trim();
      for (const t of tracks) if (t.genre_id === id) ((t.genre = name.trim()), (t.dirty = true));
    } else if (op === 'set_color') {
      key = 'history-genre-color';
      args = { name: nameOf(id) };
      const c = String(a.color);
      (GENRES[id - 1] as [string, string])[1] = c;
      for (const t of tracks) if (t.genre_id === id) t.genre_color = c;
    } else if (op === 'set_favorite') {
      key = 'history-genre-favorite';
      args = { name: nameOf(id) };
      if (a.favorite) favorites.add(id);
      else favorites.delete(id);
    } else if (op === 'set_parent') {
      const parent = a.parent == null ? null : Number(a.parent);
      key = parent ? 'history-genre-parent' : 'history-genre-unparent';
      args = { name: nameOf(id), family: parent ? nameOf(parent) : '' };
      if (parent) parents.set(id, parent);
      else parents.delete(id);
    } else if (op === 'merge' || op === 'delete') {
      const dest = op === 'merge' ? Number(a.into) : a.destination == null ? null : Number(a.destination);
      key = op === 'merge' ? 'history-genre-merge' : dest ? 'history-genre-delete-to' : 'history-genre-delete';
      args = op === 'merge' ? { from: nameOf(id), into: nameOf(dest as number) } : { name: nameOf(id), into: dest ? nameOf(dest) : '' };
      for (const t of tracks) {
        if (t.genre_id !== id) continue;
        t.dirty = true;
        t.genre_id = dest;
        t.genre = dest ? nameOf(dest) : null;
        t.genre_color = dest ? (GENRES[dest - 1]?.[1] ?? null) : null;
      }
      if (op === 'merge' && dest) aliases.set(dest, [...(aliases.get(dest) ?? []), nameOf(id)]);
      removedGenres.add(id);
    }
    const act = state(null, []);
    return {
      action: { id: 0, description_key: key, args_json: JSON.stringify(args), tracks: [] },
      can_undo: act.can_undo,
      can_redo: act.can_redo,
    };
  },

  /** Apaga os gêneros sem faixa e sem estrela, numa ação (como o app de verdade). */
  genreDeleteEmpty(): GenreResult & { deleted: number } {
    const doomed = deletableEmpty(mockLibrary.genres());
    for (const g of doomed) {
      removedGenres.add(g.id);
      parents.delete(g.id);
    }
    const act = state(null, []);
    return {
      deleted: doomed.length,
      action: doomed.length
        ? { id: 0, description_key: 'history-genre-delete-empty', args_json: JSON.stringify({ count: String(doomed.length) }), tracks: [] }
        : null,
      can_undo: act.can_undo,
      can_redo: act.can_redo,
    };
  },

  /** Agrupa gêneros numa família; as variações do nome são mescladas nela. */
  genreGroup(a: Record<string, unknown>): GenreResult & { family: number } {
    let family = a.familyId == null ? 0 : Number(a.familyId);
    if (!family) {
      const name = String(a.familyName ?? '').trim();
      if (!name || GENRES.some(([n]) => lower(n) === lower(name))) throw { code: 'invalid-value', detail: name };
      GENRES.push([name, '#8A90A0']);
      family = GENRES.length;
    }
    for (const d of (a.duplicates as number[]) ?? []) mockLibrary.genreOp('merge', { from: d, into: family });
    for (const s of (a.styles as number[]) ?? []) parents.set(s, family);
    const act = state(null, []);
    return {
      family,
      action: {
        id: 0,
        description_key: 'history-genre-group',
        args_json: JSON.stringify({ family: GENRES[family - 1]?.[0] ?? '', count: String(((a.styles as number[]) ?? []).length) }),
        tracks: [],
      },
      can_undo: act.can_undo,
      can_redo: act.can_redo,
    };
  },

  update(ids: number[], edits: Edit[]): ChangeResult {
    return mockLibrary.applyEach(ids.map((id) => [id, edits] as [number, Edit[]]), 'history-edit');
  },

  /** Faixas com gênero que o DJ ainda não confirmou (contagem da lateral). */
  genreUnconfirmedCount(): number {
    return tracks.filter((t) => t.status !== 'missing' && t.genre && t.genre_state !== 'confirmed').length;
  },

  /** "Está certo" / "Errado": muda o estado do gênero das faixas, numa ação desfazível. */
  setGenreState(ids: number[], target: GenreState, key?: string): ChangeResult {
    const changes: Change[] = [];
    for (const t of tracks.filter((x) => ids.includes(x.id))) {
      if (!t.genre || t.genre_state === target) continue;
      changes.push({ id: t.id, field: 'genre_state', old: t.genre_state, neu: target });
      t.genre_state = target;
    }
    if (!changes.length) return state(null, []);
    for (let i = actions.length - 1; i >= 0; i--) if (actions[i]?.undone) actions.splice(i, 1);
    const touched = [...new Set(changes.map((c) => c.id))];
    const a: Action = {
      id: (actions.at(-1)?.id ?? 0) + 1,
      description_key: key ?? (target === 'confirmed' ? 'history-genre-confirm' : 'history-genre-doubt'),
      args_json: JSON.stringify({ count: touched.length }),
      tracks: touched,
      changes,
      undone: false,
      at: Math.floor(Date.now() / 1000),
    };
    actions.push(a);
    return state(a, touched);
  },

  /** Edições próprias para cada faixa, numa única ação (extrair do nome do arquivo). */
  applyEach(items: [number, Edit[]][], key: string, genreState: GenreState | null = null): ChangeResult {
    const changes: Change[] = [];
    const fields: string[] = [];
    for (const [id, edits] of items) {
      const t = tracks.find((x) => x.id === id);
      if (!t) continue;
      for (const e of edits) {
        if (!fields.includes(e.field)) fields.push(e.field);
        const neu = e.value?.trim() ? e.value.trim() : e.field === 'rating' ? '0' : null;
        const old = get(t, e.field);
        if (old === neu) continue;
        set(t, e.field, neu);
        changes.push({ id: t.id, field: e.field, old, neu });
        if (e.field === 'genre' && neu) {
          // Quem escolheu o gênero: o DJ confirma; sugestão em lote fica sem revisão (spec §11.2.2).
          const target = genreState ?? (key === 'history-suggestion' ? 'unreviewed' : 'confirmed');
          if (t.genre_state !== target) {
            changes.push({ id: t.id, field: 'genre_state', old: t.genre_state, neu: target });
            t.genre_state = target;
          }
        }
      }
    }
    if (!changes.length) return state(null, []);
    // Ação nova descarta o "refazer".
    for (let i = actions.length - 1; i >= 0; i--) if (actions[i]?.undone) actions.splice(i, 1);
    const touched = [...new Set(changes.map((c) => c.id))];
    const a: Action = {
      id: (actions.at(-1)?.id ?? 0) + 1,
      description_key: key,
      args_json: JSON.stringify({ count: touched.length, fields }),
      tracks: touched,
      changes,
      undone: false,
      at: Math.floor(Date.now() / 1000),
    };
    actions.push(a);
    return state(a, touched);
  },

  undo(): ChangeResult {
    const a = actions.filter((x) => !x.undone).at(-1);
    if (!a) return state(null, []);
    for (const c of [...a.changes].reverse()) applyChange(c, c.old);
    a.undone = true;
    return state(a, a.tracks);
  },

  redo(): ChangeResult {
    const a = actions.find((x) => x.undone);
    if (!a) return state(null, []);
    for (const c of a.changes) applyChange(c, c.neu);
    a.undone = false;
    return state(a, a.tracks);
  },

  /** Extrai campos do nome do arquivo com o padrão pedido (ou `Artista - Título (Versão)`). */
  filenamePreview(ids: number[], pattern: string | null): PreviewRow[] {
    const src = pattern?.trim() || '{artist} - {title} ({version})|{artist} - {title}';
    const regexes = src.split('|').map((p) => {
      const names: string[] = [];
      const body = p
        .split(/(\{\w+\})/)
        .map((part) => {
          const m = /^\{(\w+)\}$/.exec(part);
          if (!m) return part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
          names.push(m[1] as string);
          return '(.+?)';
        })
        .join('');
      return { src: p, names, re: new RegExp(`^${body}$`) };
    });
    return tracks
      .filter((t) => ids.includes(t.id))
      .map((t) => {
        const file = t.rel_path.split('/').pop() ?? t.rel_path;
        const stem = file.replace(/\.[^.]+$/, '');
        for (const r of regexes) {
          const m = r.re.exec(stem);
          if (!m) continue;
          const fields = r.names
            .map((n, i) => ({ field: n, value: (m[i + 1] ?? '').trim() }))
            .filter((f) => f.field !== 'track' && f.value);
          return { id: t.id, file_name: file, pattern: r.src, fields };
        }
        return { id: t.id, file_name: file, pattern: null, fields: [] };
      });
  },

  filenameApply(ids: number[], pattern: string | null, fields: string[], overwrite: boolean): ChangeResult {
    const items = mockLibrary.filenamePreview(ids, pattern).map((p): [number, Edit[]] => {
      const t = tracks.find((x) => x.id === p.id) as TrackRow;
      const edits = p.fields
        .filter((f) => fields.includes(f.field) && (overwrite || get(t, f.field as Edit['field']) == null))
        .map((f) => ({ field: f.field as Edit['field'], value: f.value }));
      return [p.id, edits];
    });
    return mockLibrary.applyEach(items.filter(([, e]) => e.length), 'history-filename');
  },

  /** Duplicatas simuladas: um grupo idêntico e um de possível versão. */
  duplicates(): Duplicates {
    const member = (id: number, keep: boolean): DupMember => {
      const t = tracks[id - 1] as TrackRow;
      return {
        id,
        rel_path: t.rel_path,
        source: 'D:/Musicas',
        format: t.format,
        bitrate: t.bitrate,
        file_size: 30_000_000 + id * 100_000,
        rating: t.rating,
        genre: t.genre,
        title: t.title,
        artist: t.artist,
        filled: 5,
        keep,
      };
    };
    const withConvertible = (g: Omit<DupGroup, 'convertible'>): DupGroup => ({
      ...g,
      convertible: g.level === 'same-song' || g.level === 'same-audio',
    });
    const all: DupGroup[] = [
      { key: 'identical:1,2', level: 'identical' as const, members: [member(1, true), member(2, false)], recoverable_bytes: 30_200_000 },
      { key: 'same-audio:6,7,8', level: 'same-audio' as const, members: [member(6, true), member(7, false), member(8, false)], recoverable_bytes: 61_300_000 },
      { key: 'same-song:9,10,11', level: 'same-song' as const, members: [member(9, true), member(10, false), member(11, false)], recoverable_bytes: 60_200_000 },
      { key: 'same-song:12,13', level: 'same-song' as const, members: [{ ...member(12, true), format: 'mp3', bitrate: 192 }, { ...member(13, false), format: 'mp3', bitrate: 128 }], recoverable_bytes: 3_800_000 },
      { key: 'version:3,4,5', level: 'version' as const, members: [member(3, true), member(4, false), member(5, false)], recoverable_bytes: 60_900_000 },
    ].map(withConvertible).filter((g) => !dupGone.has(g.key));
    const auto = all.filter((g) => g.level === 'identical' || g.level === 'same-audio');
    return {
      groups: all,
      files: all.reduce((n, g) => n + g.members.length, 0),
      recoverable_bytes: all.reduce((n, g) => n + g.recoverable_bytes, 0),
      auto: {
        groups: auto.length,
        files: auto.reduce((n, g) => n + g.members.length - 1, 0),
        bytes: auto.reduce((n, g) => n + g.recoverable_bytes, 0),
      },
    };
  },
  /** Resolve em massa os grupos de áudio igual (simulado); devolve o resumo do fim. */
  /** Conversão para MP3 320 simulada: resolve os grupos pedidos. */
  dupConvert(keys: string[]): DupBulkDone {
    const groups = mockLibrary.duplicates().groups.filter((g) => keys.includes(g.key));
    for (const g of groups) dupGone.add(g.key);
    const st = state(null, []);
    return {
      groups: groups.length,
      resolved: groups.length,
      trashed: groups.reduce((n, g) => n + g.members.length, 0),
      converted: groups.length,
      bytes_freed: groups.reduce((n, g) => n + g.recoverable_bytes, 0),
      skipped: [],
      failed: [],
      canceled: false,
      can_undo: st.can_undo,
      can_redo: st.can_redo,
    };
  },
  dupApplyAuto(): DupBulkDone {
    const auto = mockLibrary.duplicates().groups.filter((g) => g.level === 'identical' || g.level === 'same-audio');
    for (const g of auto) dupGone.add(g.key);
    const st = state(null, []);
    return {
      groups: auto.length,
      resolved: auto.length,
      trashed: auto.reduce((n, g) => n + g.members.length - 1, 0),
      converted: 0,
      bytes_freed: auto.reduce((n, g) => n + g.recoverable_bytes, 0),
      skipped: [],
      failed: [],
      canceled: false,
      can_undo: st.can_undo,
      can_redo: st.can_redo,
    };
  },
  dupIgnore(key: string, on: boolean): null {
    if (on) dupGone.add(key);
    else dupGone.delete(key);
    return null;
  },
  /** "Limpar" da lista Para revisar: as faixas marcadas vão para a lixeira (somem da biblioteca). */
  reviewClear(): ResolveReport {
    const marked = tracks.filter((t) => t.review && t.status !== 'missing');
    for (const t of marked) {
      t.status = 'missing';
      dismissed.add(t.id);
    }
    const st = state(null, []);
    return { trashed: marked.length, failed: [], can_undo: st.can_undo, can_redo: st.can_redo };
  },
  dupResolve(key: string): ResolveReport {
    dupGone.add(key);
    const st = state(null, []);
    return { trashed: key.split(':')[1]?.split(',').length ? (key.split(':')[1] as string).split(',').length - 1 : 0, failed: [], can_undo: st.can_undo, can_redo: st.can_redo };
  },

  /** Sugestões de BPM simuladas para as faixas sem BPM (confiança variada). */
  runBpm(ids: number[] | null = null, exclude: number[] = []): void {
    if (ids) {
      // Reanálise de faixas específicas: o melhor andamento que não seja um dos recusados.
      for (const id of ids) {
        const i = bpmSuggestions.findIndex((s) => s.track_id === id);
        if (i >= 0) bpmSuggestions.splice(i, 1);
        const cands = [118 + (id % 20), 130, 98, 140, 124];
        const ok = cands.filter((c) => !exclude.some((e) => Math.abs(c - e) <= e * 0.03));
        const [pick = 128, ...rest] = ok;
        bpmSuggestions.push({
          id: nextSuggestion++,
          track_id: id,
          module: 'bpm',
          field: 'bpm',
          value_json: String(pick),
          confidence: 0.55,
          alternatives_json: JSON.stringify(rest.slice(0, 3).map((v, n) => [v, 0.4 - n * 0.08])),
        });
      }
      return;
    }
    const missing = tracks.filter((t) => t.bpm == null && t.status !== 'missing').slice(0, 120);
    for (const t of missing) {
      if (!bpmSuggestions.some((s) => s.track_id === t.id)) {
        const conf = 0.5 + (t.id % 5) * 0.12;
        bpmSuggestions.push({
          id: nextSuggestion++,
          track_id: t.id,
          module: 'bpm',
          field: 'bpm',
          value_json: String(118 + (t.id % 20)),
          confidence: Math.min(0.99, conf),
          alternatives_json: JSON.stringify([[59 + (t.id % 10), 0.4], [236 + (t.id % 20), 0.4]]),
        });
      }
    }
  },
  /** Tom simulado: um tom Camelot por faixa, com o relativo e o vizinho como alternativas. */
  runKey(ids: number[] | null = null): void {
    const todo = ids
      ? tracks.filter((t) => ids.includes(t.id))
      : tracks.filter((t) => !t.key && t.status !== 'missing').slice(0, 120);
    for (const t of todo) {
      const i = keySuggestions.findIndex((s) => s.track_id === t.id);
      if (i >= 0) keySuggestions.splice(i, 1);
      const k = (t.id * 7) % 24;
      const relative = (k + 12) % 24;
      const neighbor = k < 12 ? (k + 1) % 12 : 12 + ((k - 11) % 12);
      keySuggestions.push({
        id: nextSuggestion++,
        track_id: t.id,
        module: 'key',
        field: 'key',
        value_json: JSON.stringify(CAMELOT[k]),
        confidence: Math.min(0.97, 0.45 + (t.id % 6) * 0.1),
        alternatives_json: JSON.stringify([
          [CAMELOT[relative], 0.4],
          [CAMELOT[neighbor], 0.25],
          [CAMELOT[(k + 5) % 24], 0.05],
        ]),
      });
    }
  },
  /** Energia simulada: LUFS entram direto (uma ação), energia vira sugestão, drop vira artefato. */
  runEnergy(ids: number[] | null = null): number | null {
    const todo = ids
      ? tracks.filter((t) => ids.includes(t.id))
      : tracks.filter((t) => t.energy == null && t.status !== 'missing').slice(0, 120);
    for (const t of todo) {
      const i = energySuggestions.findIndex((s) => s.track_id === t.id);
      if (i >= 0) energySuggestions.splice(i, 1);
      energySuggestions.push({
        id: nextSuggestion++,
        track_id: t.id,
        module: 'energy',
        field: 'energy',
        value_json: String(3 + (t.id % 8)),
        confidence: 0.6,
        alternatives_json: null,
      });
      drops.set(t.id, 30_000 + (t.id % 6) * 16_000);
    }
    const res = mockLibrary.applyEach(
      todo.map((t): [number, Edit[]] => [t.id, [{ field: 'lufs', value: (-6 - (t.id % 9) - 0.4).toFixed(1) }]]),
      'history-loudness',
    );
    return res.action?.id ?? null;
  },
  /**
   * Preparo do Garimpo: sugestão de gênero (palpite do último treino) e de BPM para as faixas
   * pedidas, sem aplicar nada. O gênero é refeito a cada chamada; o BPM só nas que não têm.
   */
  prepare(genreIds: number[], bpmIds: number[]): { timbre: number; bpm: number; genre: number } {
    if (genreIds.length && !model) mockLibrary.modelRefresh();
    const out = { timbre: 0, bpm: 0, genre: 0 };
    const find = (id: number): TrackRow | undefined => tracks.find((x) => x.id === id && x.status !== 'missing');
    for (const id of genreIds) {
      const t = find(id);
      if (!t) continue;
      const i = genreSuggestions.findIndex((s) => s.track_id === id);
      if (i >= 0) genreSuggestions.splice(i, 1);
      const guess = !(t.genre && t.genre_state === 'confirmed') && analyzed(t) ? guessFor(t) : null;
      if (guess && (!t.genre || diverges(t, guess))) {
        genreSuggestions.push({
          id: nextSuggestion++,
          track_id: id,
          module: 'genre',
          field: 'genre',
          value_json: JSON.stringify(guess.genre),
          confidence: guess.confidence,
          alternatives_json: JSON.stringify(guess.alternatives),
        });
        out.genre++;
      }
    }
    for (const id of bpmIds) {
      const t = find(id);
      if (!t || t.bpm != null || bpmSuggestions.some((s) => s.track_id === id)) continue;
      bpmSuggestions.push({
        id: nextSuggestion++,
        track_id: id,
        module: 'bpm',
        field: 'bpm',
        value_json: String(118 + (id % 20)),
        confidence: Math.min(0.99, 0.5 + (id % 5) * 0.12),
        alternatives_json: JSON.stringify([[59 + (id % 10), 0.4], [236 + (id % 20), 0.4]]),
      });
      out.bpm++;
    }
    return out;
  },
  /** Gênero simulado: sugere para as faixas sem gênero, com o gênero "vizinho" de alternativa. */
  suggestGenres(): { suggested: number; learned: number; genres: number; accuracy: number; swaps: number; not_analyzed: number; not_enough: boolean } {
    genreSuggestions.length = 0;
    const known = GENRES.map(([n]) => n);
    const todo = tracks.filter((t) => !t.genre && t.status !== 'missing');
    // Gêneros ainda não confirmados que o detector discorda com folga: sugestão de troca.
    const swaps = tracks.filter((t) => t.genre && t.genre_state !== 'confirmed' && t.status !== 'missing' && t.id % 6 === 0).slice(0, 40);
    for (const t of [...todo.slice(0, 600), ...swaps]) {
      let g = t.id % known.length;
      if (known[g] === t.genre) g = (g + 1) % known.length;
      genreSuggestions.push({
        id: nextSuggestion++,
        track_id: t.id,
        module: 'genre',
        field: 'genre',
        value_json: JSON.stringify(known[g]),
        confidence: t.genre ? 0.8 + (t.id % 3) * 0.05 : Math.min(0.95, 0.4 + (t.id % 7) * 0.09),
        alternatives_json: JSON.stringify([
          [known[(g + 1) % known.length], 0.3],
          [known[(g + 2) % known.length], 0.1],
        ]),
      });
    }
    return {
      suggested: Math.min(600, todo.length),
      learned: tracks.filter((t) => t.genre && t.genre_state === 'confirmed').length,
      swaps: swaps.length,
      genres: known.length,
      accuracy: 0.78,
      not_analyzed: Math.max(0, todo.length - 600),
      not_enough: false,
    };
  },
  // ---- Treinar e Revisar gêneros (spec §11.2.3 e §11.2.4): modelo simulado ----

  /** Refaz o "modelo": guarda quantas confirmadas havia e o acerto estimado a partir disso. */
  modelRefresh(): ModelStatus {
    const confirmed = tracks.filter((t) => t.genre && t.genre_state === 'confirmed').length;
    model = { confirmed, accuracy: Math.min(0.95, 0.45 + confirmed * 0.0006), genres: suggestable() };
    return mockLibrary.modelStatus();
  },

  /** Contagens de agora (ao vivo); acerto e palpites só mudam no último treino. */
  modelStatus(): ModelStatus {
    const tally = genreTally();
    const genres = tally.map((g) => ({ ...g, suggestable: g.confirmed >= MIN_PER_GENRE }));
    const names = model?.genres ?? [];
    const ready = names.length >= 2;
    const has_families = parents.size > 0;
    const accuracy = ready ? (model?.accuracy ?? 0) : 0;
    return {
      ready,
      accuracy,
      family_accuracy: has_families ? Math.min(0.97, accuracy + 0.26) : accuracy,
      has_families,
      refine: mockLibrary.refineQueue(null).total,
      learned: model?.confirmed ?? 0,
      min_per_genre: MIN_PER_GENRE,
      genres,
      confusions: ready
        ? names.slice(0, 3).flatMap((a, i) => {
            const b = names[i + 1];
            return b ? [{ a, b, tracks: 9 - i * 3, same_family: familyName(a) === familyName(b) && styled(familyName(a)) }] : [];
          })
        : [],
      confirmed: tracks.filter((t) => t.genre && t.genre_state === 'confirmed').length,
      unconfirmed: tracks.filter((t) => t.genre && t.genre_state !== 'confirmed' && t.status !== 'missing').length,
    };
  },

  /** Próximo lote: sementes enquanto faltam exemplos; depois divergências e dúvidas. */
  trainQueue(exclude: number[], focus: [string, string] | null): TrainItem[] {
    mockLibrary.modelRefresh();
    const skip = new Set(exclude);
    const per = confirmedPer();
    const lacks = (g: string | null): boolean => !!g && (per.get(g.toLowerCase()) ?? 0) < MIN_PER_GENRE;
    const inFocus = (g: string | null): boolean => !focus || (!!g && focus.some((f) => f.toLowerCase() === g.toLowerCase()));
    const scored = tracks
      .filter((t) => t.status !== 'missing' && t.genre_state !== 'confirmed' && !skip.has(t.id))
      .map((t) => {
        const guess = guessFor(t);
        if (!inFocus(t.genre) && !inFocus(guess?.genre ?? null)) return null;
        if (guess && diverges(t, guess)) return { t, guess, why: 'disagree' as const, score: 2 + guess.confidence };
        if (lacks(t.genre)) return { t, guess, why: 'seed' as const, score: 1.5 - (t.id % 50) * 0.001 };
        const second = guess?.alternatives[0]?.[1] ?? 0;
        if (guess && second > 0) return { t, guess, why: 'uncertain' as const, score: 1 - (guess.confidence - second) };
        return null;
      })
      .filter((x) => x !== null)
      .sort((a, b) => b.score - a.score || a.t.id - b.t.id);
    const perGenre = new Map<string, number>();
    const out: TrainItem[] = [];
    for (const s of scored) {
      const key = (s.t.genre ?? '').toLowerCase();
      const n = perGenre.get(key) ?? 0;
      if (n >= 10) continue;
      perGenre.set(key, n + 1);
      out.push({ row: { ...s.t }, why: s.why, guess: s.guess });
      if (out.length >= 20) break;
    }
    return out;
  },

  /** Palpite e as 3 confirmadas mais parecidas (aqui: do mesmo gênero palpitado, por proximidade de id). */
  trainCard(id: number): TrainCard {
    const t = tracks.find((x) => x.id === id);
    const guess = t ? guessFor(t) : null;
    if (!t || !guess) return { guess: null, neighbors: [] };
    const neighbors = tracks
      .filter((x) => x.id !== id && x.genre_state === 'confirmed' && x.genre?.toLowerCase() === guess.genre.toLowerCase())
      .sort((a, b) => Math.abs(a.id - id) - Math.abs(b.id - id))
      .slice(0, 3)
      .map((x, i) => ({ id: x.id, title: x.title, artist: x.artist, genre: x.genre, genre_color: x.genre_color, similarity: 0.93 - i * 0.04 }));
    return { guess, neighbors };
  },

  /** Probabilidades do modelo (mesmo palpite do cartão de treino, sem as vizinhas). */
  genreOdds(id: number): GenreOdds {
    if (!model) mockLibrary.modelRefresh();
    const t = tracks.find((x) => x.id === id);
    if (!mockLibrary.modelStatus().ready) return { ready: false, analyzed: false, guess: null };
    return { ready: true, analyzed: !!t, guess: t ? guessFor(t) : null };
  },

  /** "Tirar esta faixa do treino": o gênero continua, mas deixa de ser confirmado. */
  untrain(ids: number[]): ChangeResult {
    return mockLibrary.setGenreState(ids, 'file', 'history-genre-untrain');
  },

  /** "Esquecer o treino deste gênero": as confirmadas nele voltam a "do arquivo". */
  forget(genreId: number): ChangeResult {
    const name = GENRES[genreId - 1]?.[0].toLowerCase();
    const ids = tracks.filter((t) => t.genre_state === 'confirmed' && t.genre?.toLowerCase() === name).map((t) => t.id);
    return mockLibrary.setGenreState(ids, 'file', 'history-genre-forget');
  },

  review(): ReviewOverview {
    if (!model) mockLibrary.modelRefresh();
    const ready = mockLibrary.modelStatus().ready;
    const groups = genreTally()
      .map((g) => {
        const open = pending(g.name);
        // Acerto simulado do gênero: só quando há confirmadas para medir (como no app de verdade).
        const accuracy = ready && g.confirmed >= 5 ? 0.62 + ((g.id * 7) % 9) * 0.04 : null;
        return {
          ...g,
          total: open.length + g.confirmed,
          unconfirmed: open.length,
          divergent: ready ? open.filter((t) => diverging(t)).length : 0,
          accuracy,
          checked: Math.min(g.confirmed, 150),
        };
      })
      .filter((g) => g.unconfirmed > 0)
      .sort((a, b) => Number(b.favorite) - Number(a.favorite) || b.divergent - a.divergent || b.unconfirmed - a.unconfirmed || a.name.localeCompare(b.name));
    const tally = genreTally();
    const families = [...new Set(parents.values())].map((id) => {
      const [name, color] = GENRES[id - 1] as [string, string];
      const members = tally.filter((g) => g.id === id || g.parent === id);
      const confirmed = members.reduce((n, g) => n + g.confirmed, 0);
      return {
        id,
        name,
        color,
        favorite: favorites.has(id),
        accuracy: ready && confirmed >= 5 ? 0.9 + (id % 4) * 0.02 : null,
        checked: Math.min(confirmed, 150),
        tracks: members.reduce((n, g) => n + tracks.filter((t) => t.status !== 'missing' && lower(t.genre) === lower(g.name)).length, 0),
        confirmed,
      };
    });
    return {
      model_ready: ready,
      confirmed: tracks.filter((t) => t.genre && t.genre_state === 'confirmed').length,
      unconfirmed: groups.reduce((n, g) => n + g.unconfirmed, 0),
      divergent: groups.reduce((n, g) => n + g.divergent, 0),
      groups,
      families,
    };
  },

  /** Fila Refinar: faixas cujo gênero é uma família, com um estilo palpitado dentro dela. */
  refineQueue(family: number | null): import('../ipc').RefineQueue {
    const families = new Set(parents.values());
    const names = new Map([...families].map((id) => [lower(GENRES[id - 1]?.[0]), id]));
    const waiting = tracks.filter((t) => t.status !== 'missing' && t.genre_id != null && families.has(t.genre_id) && (family == null || t.genre_id === family));
    const items = waiting.slice(0, 300).map((t) => {
      const kids = [...parents].filter(([, p]) => p === names.get(lower(t.genre))).map(([id]) => id);
      const id = kids[t.id % Math.max(1, kids.length)];
      const guess =
        id && t.id % 5 !== 0
          ? {
              genre: GENRES[id - 1]?.[0] ?? '',
              confidence: 0.45 + (t.id % 6) * 0.08,
              alternatives: [] as [string, number][],
              family: t.genre ?? '',
              family_confidence: 0.93,
              has_styles: true,
            }
          : null;
      return { row: { ...t }, guess };
    });
    items.sort((a, b) => (b.guess?.confidence ?? -1) - (a.guess?.confidence ?? -1));
    return { total: waiting.length, items };
  },

  reviewGroup(genreId: number): ReviewDetail {
    if (!model) mockLibrary.modelRefresh();
    const ready = mockLibrary.modelStatus().ready;
    const name = GENRES[genreId - 1]?.[0] ?? '';
    const open = pending(name);
    const byTarget = new Map<string, { t: TrackRow; confidence: number }[]>();
    const agree: number[] = [];
    let unanalyzed = 0;
    for (const t of open) {
      if (!analyzed(t)) unanalyzed++;
      else if (ready && diverging(t)) {
        const g = guessFor(t) as GenreGuess;
        byTarget.set(g.genre, [...(byTarget.get(g.genre) ?? []), { t, confidence: g.confidence }]);
      } else agree.push(t.id);
    }
    const clusters = [...byTarget.entries()]
      .map(([genre, list]) => ({
        genre,
        color: GENRES.find(([n]) => n === genre)?.[1] ?? null,
        count: list.length,
        avg_confidence: list.reduce((n, m) => n + m.confidence, 0) / list.length,
        members: list
          .sort((a, b) => b.confidence - a.confidence || a.t.id - b.t.id)
          .slice(0, 300)
          .map(({ t, confidence }) => ({ id: t.id, title: t.title, artist: t.artist, bpm: t.bpm, confidence })),
      }))
      .sort((a, b) => b.count - a.count || a.genre.localeCompare(b.genre));
    return { model_ready: ready, clusters, agree, unanalyzed, all: open.map((t) => t.id) };
  },

  playlistList(): { id: number; parent_id: number | null; name: string; is_folder: boolean; count: number }[] {
    return [...playlists]
      .map(([id, p]) => ({ id, parent_id: p.parent_id, name: p.name, is_folder: p.is_folder, count: p.tracks.length }))
      .sort((a, b) => a.name.localeCompare(b.name));
  },
  playlistTracks(id: number): number[] {
    return [...(playlists.get(id)?.tracks ?? [])];
  },
  /** Registra mudanças de playlist (`[id, antes, depois]`) como uma ação desfazível. */
  playlistChange(edits: [number, PlaylistSnap | null, PlaylistSnap | null][], key: string, args: Record<string, unknown>): ChangeResult {
    const enc = (v: PlaylistSnap | null) => (v ? JSON.stringify(v) : null);
    for (const [id, , neu] of edits) setPlaylist(id, enc(neu));
    for (let i = actions.length - 1; i >= 0; i--) if (actions[i]?.undone) actions.splice(i, 1);
    const a: Action = {
      id: (actions.at(-1)?.id ?? 0) + 1,
      description_key: key,
      args_json: JSON.stringify(args),
      tracks: [],
      changes: edits.map(([id, old, neu]) => ({ id, field: 'playlist' as const, old: enc(old), neu: enc(neu) })),
      undone: false,
      at: Math.floor(Date.now() / 1000),
    };
    actions.push(a);
    return state(a, []);
  },
  playlistCreate(name: string, parent: number | null, isFolder: boolean): ChangeResult & { id: number } {
    const id = nextPlaylist++;
    const n = name.trim();
    const snap = { name: n, parent_id: parent, is_folder: isFolder, tracks: [] };
    return {
      ...mockLibrary.playlistChange([[id, null, snap]], isFolder ? 'history-playlist-folder-create' : 'history-playlist-create', { name: n }),
      id,
    };
  },
  playlistRename(id: number, name: string): ChangeResult {
    const old = playlists.get(id);
    const n = name.trim();
    if (!old || !n || n === old.name) return state(null, []);
    return mockLibrary.playlistChange([[id, old, { ...old, name: n }]], 'history-playlist-rename', { name: n });
  },
  playlistMove(id: number, parent: number | null): ChangeResult {
    const old = playlists.get(id);
    if (!old || old.parent_id === parent) return state(null, []);
    return mockLibrary.playlistChange([[id, old, { ...old, parent_id: parent }]], 'history-playlist-move', { name: old.name });
  },
  playlistDelete(id: number): ChangeResult {
    const head = playlists.get(id);
    if (!head) return state(null, []);
    const ids = [id];
    for (let i = 0; i < ids.length; i++) for (const [k, p] of playlists) if (p.parent_id === ids[i]) ids.push(k);
    const edits = ids.reverse().map((k) => [k, playlists.get(k) ?? null, null] as [number, PlaylistSnap | null, null]);
    return mockLibrary.playlistChange(edits, 'history-playlist-delete', { name: head.name });
  },
  playlistEditTracks(id: number, key: string, f: (tracks: number[]) => number[]): ChangeResult {
    const old = playlists.get(id);
    if (!old || old.is_folder) return state(null, []);
    const tracks = f([...old.tracks]);
    if (tracks.join() === old.tracks.join()) return state(null, []);
    return mockLibrary.playlistChange([[id, old, { ...old, tracks }]], key, {
      name: old.name,
      count: Math.max(1, Math.abs(tracks.length - old.tracks.length)),
    });
  },
  playlistAddTracks(id: number, ids: number[]): ChangeResult {
    return mockLibrary.playlistEditTracks(id, 'history-playlist-add', (t) => [...t, ...ids.filter((x, i) => !t.includes(x) && ids.indexOf(x) === i)]);
  },
  playlistRemoveTracks(id: number, ids: number[]): ChangeResult {
    return mockLibrary.playlistEditTracks(id, 'history-playlist-remove', (t) => t.filter((x) => !ids.includes(x)));
  },
  playlistMoveTracks(id: number, ids: number[], to: number): ChangeResult {
    return mockLibrary.playlistEditTracks(id, 'history-playlist-reorder', (t) => {
      const block = t.filter((x) => ids.includes(x));
      const rest = t.filter((x) => !ids.includes(x));
      rest.splice(Math.min(to, rest.length), 0, ...block);
      return rest;
    });
  },
  smartLists(): { id: number; name: string; query: string; count: number }[] {
    return [...smart]
      .map(([id, l]) => {
        let count = 0;
        try {
          count = mockLibrary.query({ ...(JSON.parse(l.query) as TrackQuery), offset: 0, limit: 1 }).total;
        } catch {
          // filtro estragado conta como vazio
        }
        return { id, name: l.name, query: l.query, count };
      })
      .sort((a, b) => a.name.localeCompare(b.name));
  },
  /** Registra uma mudança de lista como ação desfazível. */
  smartChange(id: number, old: { name: string; query: string } | null, neu: { name: string; query: string } | null, key: string): ChangeResult {
    const enc = (v: { name: string; query: string } | null) => (v ? JSON.stringify(v) : null);
    setSmart(id, enc(neu));
    for (let i = actions.length - 1; i >= 0; i--) if (actions[i]?.undone) actions.splice(i, 1);
    const a: Action = {
      id: (actions.at(-1)?.id ?? 0) + 1,
      description_key: key,
      args_json: JSON.stringify({ name: (neu ?? old)?.name ?? '' }),
      tracks: [],
      changes: [{ id, field: 'smart', old: enc(old), neu: enc(neu) }],
      undone: false,
      at: Math.floor(Date.now() / 1000),
    };
    actions.push(a);
    return state(a, []);
  },
  smartCreate(name: string, query: string): ChangeResult & { id: number } {
    const id = nextSmart++;
    return { ...mockLibrary.smartChange(id, null, { name: name.trim(), query }, 'history-smart-create'), id };
  },
  smartUpdate(id: number, name: string | null, query: string | null): ChangeResult {
    const old = smart.get(id);
    if (!old) return state(null, []);
    const neu = { name: name?.trim() || old.name, query: query ?? old.query };
    if (neu.name === old.name && neu.query === old.query) return state(null, []);
    return mockLibrary.smartChange(id, old, neu, neu.query === old.query ? 'history-smart-rename' : 'history-smart-update');
  },
  smartDelete(id: number): ChangeResult {
    const old = smart.get(id);
    return old ? mockLibrary.smartChange(id, old, null, 'history-smart-delete') : state(null, []);
  },
  profileChange(id: number, old: ExportProfile | null, neu: ExportProfile | null, key: string): ChangeResult {
    const enc = (v: ExportProfile | null) => (v ? JSON.stringify(v) : null);
    setProfile(id, enc(neu));
    for (let i = actions.length - 1; i >= 0; i--) if (actions[i]?.undone) actions.splice(i, 1);
    const a: Action = {
      id: (actions.at(-1)?.id ?? 0) + 1,
      description_key: key,
      args_json: JSON.stringify({ name: (neu ?? old)?.name ?? '' }),
      tracks: [],
      changes: [{ id, field: 'profile', old: enc(old), neu: enc(neu) }],
      undone: false,
      at: Math.floor(Date.now() / 1000),
    };
    actions.push(a);
    return state(a, []);
  },
  exportProfiles(): ExportProfile[] {
    return [...profiles.values()].sort((a, b) => a.name.localeCompare(b.name));
  },
  exportProfileCreate(name: string, config: string, destination: string): ChangeResult & { id: number } {
    const id = nextProfile++;
    const p = { id, name: name.trim(), config, destination: destination.trim() };
    return { ...mockLibrary.profileChange(id, null, p, 'history-profile-create'), id };
  },
  exportProfileUpdate(id: number, patch: ExportProfilePatch): ChangeResult {
    const old = profiles.get(id);
    if (!old) return state(null, []);
    const neu = {
      ...old,
      name: patch.name?.trim() || old.name,
      config: patch.config ?? old.config,
      destination: patch.destination?.trim() ?? old.destination,
    };
    if (JSON.stringify(neu) === JSON.stringify(old)) return state(null, []);
    const rename = neu.config === old.config && neu.destination === old.destination;
    return mockLibrary.profileChange(id, old, neu, rename ? 'history-profile-rename' : 'history-profile-update');
  },
  exportProfileDelete(id: number): ChangeResult {
    const old = profiles.get(id);
    return old ? mockLibrary.profileChange(id, old, null, 'history-profile-delete') : state(null, []);
  },
  /** "Copia" para o destino: o que já está lá com o mesmo tamanho fica. */
  recordExport(config: ExportConfig, destination: string): { copied: number; unchanged: number } {
    const plan = mockLibrary.exportPreview(config, '', '').samplesAll ?? [];
    const there = exportedAt.get(destination) ?? new Map<string, number>();
    let copied = 0;
    for (const [path, size] of plan) {
      if (there.get(path) !== size) copied++;
      there.set(path, size);
    }
    exportedAt.set(destination, there);
    return { copied, unchanged: plan.length - copied };
  },
  drop(id: number): number | null {
    return drops.get(id) ?? null;
  },
  suggestions(field: string = 'bpm'): PendingSuggestion[] {
    const list =
      field === 'key' ? keySuggestions : field === 'energy' ? energySuggestions : field === 'genre' ? genreSuggestions : bpmSuggestions;
    return list.map((s) => ({ ...s }));
  },
  acceptSuggestions(ids: number[], value: string | null, confirm = false): ChangeResult {
    const picked = [...bpmSuggestions, ...keySuggestions, ...energySuggestions, ...genreSuggestions].filter((s) =>
      ids.includes(s.id),
    );
    const res = mockLibrary.applyEach(
      picked.map((s): [number, Edit[]] => [
        s.track_id,
        [{ field: s.field as Edit['field'], value: value ?? String(JSON.parse(s.value_json)) }],
      ]),
      'history-suggestion',
      confirm ? 'confirmed' : null,
    );
    for (const s of picked) {
      const list =
        s.field === 'key'
          ? keySuggestions
          : s.field === 'energy'
            ? energySuggestions
            : s.field === 'genre'
              ? genreSuggestions
              : bpmSuggestions;
      list.splice(list.indexOf(s), 1);
    }
    return res;
  },
  rejectSuggestions(ids: number[]): ChangeResult {
    const all = [...bpmSuggestions, ...keySuggestions, ...energySuggestions, ...genreSuggestions].filter((s) => ids.includes(s.id));
    if (!all.length) return state(null, []);
    const changes: Change[] = all.map((s) => ({ id: s.id, field: 'suggestion', old: JSON.stringify(s), neu: null }));
    for (const c of changes) applyChange(c, null);
    for (let i = actions.length - 1; i >= 0; i--) if (actions[i]?.undone) actions.splice(i, 1);
    const touched = [...new Set(all.map((s) => s.track_id))];
    const a: Action = {
      id: (actions.at(-1)?.id ?? 0) + 1,
      description_key: 'history-suggestion-reject',
      args_json: JSON.stringify({ count: touched.length, fields: [...new Set(all.map((s) => s.field))] }),
      tracks: [],
      changes,
      undone: false,
      at: Math.floor(Date.now() / 1000),
    };
    actions.push(a);
    return state(a, []);
  },

  /** Planejador simplificado (o real fica em `djpro-export`): pastas, nome, contagens e árvore. */
  exportPreview(
    config: ExportConfig,
    rootName: string,
    destination: string | null,
  ): ExportPreview & { samplesAll?: [string, number][] } {
    const clean = (s: string) => s.replace(/[/\:|]/g, '-').replace(/[*?"<>]/g, '').trim() || '_';
    const warn = new Set<string>();
    const plan = tracks
      .filter((t) => t.status !== 'missing')
      .slice(0, 600)
      .map((t) => {
        const parts: string[] = [];
        for (const b of config.folders) {
          const fb = (u: string) => (warn.add(u), u);
          if (b.kind === 'genre') parts.push(t.genre ? clean(t.genre) : fb(b.unknown));
          else if (b.kind === 'artist') parts.push(t.artist ? clean(t.artist) : fb(b.unknown));
          else if (b.kind === 'bpm') {
            if (t.bpm) {
              const low = Math.floor(t.bpm / b.size) * b.size;
              parts.push(b.format === 'range' ? `${low}-${low + b.size - 1}` : `${low} BPM`);
            } else parts.push(fb(b.unknown));
          } else if (b.kind === 'rating') parts.push(t.rating ? `${t.rating} estrelas` : fb(b.unknown));
          else if (b.kind === 'key') parts.push(t.key ?? fb(b.unknown));
          else if (b.kind === 'year') parts.push(t.year ? String(t.year) : fb(b.unknown));
          else if (b.kind === 'original') parts.push(...t.rel_path.split('/').slice(0, -1).map(clean));
          else if (b.kind === 'text' && b.text.trim()) parts.push(clean(b.text));
        }
        const pieces: string[] = [];
        let sep = '';
        for (const k of config.name) {
          if (k.kind === 'sep') sep ||= k.text;
          else {
            const v =
              k.kind === 'bpm' ? (t.bpm ? t.bpm.toFixed(k.decimals).padStart(k.pad, '0') : '')
              : k.kind === 'genre' ? (t.genre ?? '')
              : k.kind === 'artist' ? (t.artist ?? '')
              : k.kind === 'title' ? (t.title ?? '')
              : k.kind === 'key' ? (t.key ?? '')
              : k.kind === 'rating' ? (t.rating ? String(t.rating) : '')
              : k.kind === 'year' ? (t.year ? String(t.year) : '')
              : k.kind === 'version' ? (t.version ?? '')
              : k.text;
            if (v) {
              pieces.push((pieces.length ? sep : '') + v);
              sep = '';
            }
          }
        }
        const stem = clean(pieces.join('') || t.rel_path.split('/').pop()!.replace(/.[^.]+$/, ''));
        const ext = t.format;
        return { path: [...parts, `${stem}.${ext}`], from: t.rel_path.split('/').pop() as string, size: 9_000_000 };
      });
    type B = { count: number; bytes: number; kids: Map<string, B>; samples: string[] };
    const root: B = { count: 0, bytes: 0, kids: new Map(), samples: [] };
    for (const p of plan) {
      let n = root;
      n.count++;
      n.bytes += p.size;
      for (const part of p.path.slice(0, -1)) {
        if (!n.kids.has(part)) n.kids.set(part, { count: 0, bytes: 0, kids: new Map(), samples: [] });
        n = n.kids.get(part) as B;
        n.count++;
        n.bytes += p.size;
      }
      if (n.samples.length < 3) n.samples.push(p.path.at(-1) as string);
    }
    const node = (name: string, b: B): ExportNode => ({
      name,
      count: b.count,
      bytes: b.bytes,
      warn: warn.has(name),
      children: [...b.kids.entries()].sort(([x], [y]) => x.localeCompare(y)).map(([n, c]) => node(n, c)),
      samples: b.samples,
    });
    const there = destination ? exportedAt.get(destination) : undefined;
    const inc = { fresh: 0, unchanged: 0, changed: 0, blocked: 0, bytes: 0 };
    for (const p of plan) {
      const had = there?.get(p.path.join('/'));
      if (had === undefined) (inc.fresh++, (inc.bytes += p.size));
      else if (had === p.size) inc.unchanged++;
      else (inc.changed++, (inc.bytes += p.size));
    }
    return {
      total: plan.length,
      bytes: plan.reduce((s, p) => s + p.size, 0),
      conflicts: 0,
      too_long: 0,
      tree: node(rootName, root),
      samples: plan.slice(0, 12).map((p) => ({ from: p.from, to: p.path.join('/') })),
      incremental: destination ? inc : null,
      samplesAll: plan.map((p): [string, number] => [p.path.join('/'), p.size]),
    };
  },

  /** Cues simulados por faixa (sem entrar no desfazer do mock). */
  cueOp(op: string, a: Record<string, unknown>): CueResult {
    const track = Number(a.track);
    const list = cuesByTrack.get(track) ?? [];
    const colors = ['#FF4D5E', '#FF8A3D', '#FFC043', '#3DDC84', '#00C2A8', '#2E7CF6', '#7C5CFF', '#E85CD6'];
    if (op === 'set_hot') {
      const slot = String(a.slot).toUpperCase();
      const i = list.findIndex((c) => c.slot === slot);
      const len = a.lengthMs == null ? null : Number(a.lengthMs);
      const cue: Cue = { id: i >= 0 ? (list[i] as Cue).id : nextCue++, kind: len ? 'loop' : 'hot', slot, position_ms: Number(a.positionMs), length_ms: len, label: null, color: colors['ABCDEFGH'.indexOf(slot)] ?? '#fff', state: 'active' };
      if (i >= 0) list[i] = cue;
      else list.push(cue);
    } else if (op === 'add_memory') {
      list.push({ id: nextCue++, kind: 'memory', slot: null, position_ms: Number(a.positionMs), length_ms: null, label: null, color: '#F4F4F4', state: 'active' });
    } else if (op === 'add_loop') {
      list.push({ id: nextCue++, kind: 'loop', slot: null, position_ms: Number(a.positionMs), length_ms: Number(a.lengthMs), label: null, color: '#F5A623', state: 'active' });
    } else if (op === 'update') {
      const c = list.find((x) => x.id === Number(a.cue));
      const p = (a.patch ?? {}) as Partial<Cue>;
      if (c) Object.assign(c, Object.fromEntries(Object.entries(p).filter(([, v]) => v !== undefined)));
    } else if (op === 'delete') {
      const i = list.findIndex((c) => c.id === Number(a.cue));
      if (i >= 0) list.splice(i, 1);
    }
    list.sort((x, y) => x.position_ms - y.position_ms);
    cuesByTrack.set(track, list);
    const st = state(null, []);
    return { cues: list.map((c) => ({ ...c })), action: null, can_undo: st.can_undo, can_redo: st.can_redo };
  },
  /** Depois da análise do som simulada, as parecidas passam a aparecer. */
  markTimbreReady(): void {
    timbreReady = true;
  },
  /** "Parecidas" simuladas: mesmo gênero e BPM perto pesam mais; sem análise do som, "não analisada". */
  similar(ids: number[], limit: number): import('../ipc').SimilarResult {
    const refs = tracks.filter((t) => ids.includes(t.id));
    const ref = refs[0];
    const total = tracks.length;
    if (!timbreReady || !ref || ref.bpm == null) return { items: [], analyzed: false, with_timbre: Math.round(total * 0.6), total };
    const items = tracks
      .filter((t) => !ids.includes(t.id) && t.bpm != null)
      .map((t) => {
        const timbre = Math.max(0, 1 - (((t.id * 7919) ^ (ref.id * 104729)) % 1000) / 1000 - (t.genre_id === ref.genre_id ? 0 : 0.35));
        const bpm = Math.exp(-(((Math.log((t.bpm as number) / (ref.bpm as number))) / 0.05) ** 2));
        const key: 'same' | 'compatible' | 'clash' | null =
          !t.key || !ref.key ? null : t.key === ref.key ? 'same' : parseInt(t.key) === parseInt(ref.key) || Math.abs(parseInt(t.key) - parseInt(ref.key)) === 1 ? 'compatible' : 'clash';
        const k = key === 'same' ? 1 : key === 'compatible' ? 0.8 : 0;
        const score = (timbre + 0.5 * bpm + (key ? 0.3 * k : 0)) / (1.5 + (key ? 0.3 : 0));
        return { row: { ...t }, score, timbre, bpm, key };
      })
      .sort((a, b) => b.score - a.score)
      .slice(0, limit);
    return { items, analyzed: true, with_timbre: Math.round(total * 0.6), total };
  },
  cues(track: number): Cue[] {
    return (cuesByTrack.get(track) ?? []).map((c) => ({ ...c }));
  },

  pending(): number {
    return tracks.filter((t) => t.dirty && t.status !== 'missing').length;
  },

  /** Simula a gravação: limpa a marca de pendente (as pendências não entram no desfazer). */
  writeTags(ids?: number[]): import('../ipc').WriteReport {
    const done = tracks.filter((t) => t.dirty && (!ids || ids.includes(t.id)));
    for (const t of done) t.dirty = false;
    return {
      written: done.length,
      unchanged: 0,
      failed: [],
      canceled: false,
      total: done.length,
      rows: done.map((t) => ({ ...t })),
      pending: mockLibrary.pending(),
    };
  },

  /** Waveform sintética: batida a 125 BPM com seções de energia (formato `DJW1`). */
  waveform(id: number): ArrayBuffer {
    const real = demo?.waveforms.get(id);
    if (real) return real;
    const t = tracks.find((x) => x.id === id);
    const ms = t?.duration_ms ?? 240_000;
    const bps = 200;
    const count = Math.floor((ms / 1000) * bps);
    const buf = new ArrayBuffer(16 + count * 3);
    new Uint8Array(buf, 0, 4).set([...'DJW1'].map((c) => c.charCodeAt(0)));
    const v = new DataView(buf);
    v.setUint32(4, bps, true);
    v.setUint32(8, ms, true);
    v.setUint32(12, count, true);
    const out = new Uint8Array(buf, 16);
    const r = rand(id);
    const beat = (60 / 125) * bps;
    for (let i = 0; i < count; i++) {
      const phrase = Math.floor(i / (beat * 32)) % 4;
      const energy = [0.45, 0.8, 0.3, 1][phrase] ?? 1;
      const kick = Math.exp(-((i % beat) / beat) * 5);
      const hat = (i % (beat / 2)) / (beat / 2) < 0.15 ? 1 : 0.3;
      const low = Math.min(1, energy * (0.25 + 0.75 * kick)) * 255;
      const mid = Math.min(1, energy * (0.35 + 0.2 * r())) * 200;
      const high = Math.min(1, energy * hat * (0.3 + 0.3 * r())) * 160;
      out.set([low, mid, high].map(Math.round), i * 3);
    }
    return buf;
  },

  history(id: number): HistoryEntry[] {
    return actions
      .flatMap((a) =>
        a.changes
          .filter((c) => c.id === id)
          .map((c) => ({
            action: a.id,
            at_unix: a.at,
            origin: 'user',
            field: c.field,
            old_value: c.old,
            new_value: c.neu,
            undone: a.undone,
          })),
      )
      .reverse();
  },

  state: () => {
    const s = state(null, []);
    return { can_undo: s.can_undo, can_redo: s.can_redo };
  },
};
