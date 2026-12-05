import { beforeEach, describe, expect, it, vi } from 'vitest';

// O store usa localStorage e a camada IPC (Tauri): aqui o IPC é o backend simulado do `?mock`.
const storage = new Map<string, string>();
vi.stubGlobal('localStorage', { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => void storage.set(k, v) });
vi.stubGlobal('cancelAnimationFrame', () => {});
vi.stubGlobal('requestAnimationFrame', () => 0);

const prepared: { genre: number[]; bpm: { ids: number[] } | null }[] = [];

vi.mock('../ipc', async (orig) => {
  const actual = await orig<typeof import('../ipc')>();
  const { mockLibrary: m } = await import('../dev/mockLibrary');
  const none = async () => [];
  return {
    ...actual,
    ipc: {
      ...actual.ipc,
      libraryQuery: async (q: Parameters<typeof m.query>[0]) => m.query(q),
      garimpoPrepare: async (o: { genre: number[]; bpm: { ids: number[] } | null }) => {
        prepared.push(o);
        return m.prepare(o.genre, o.bpm?.ids ?? []);
      },
      suggestionsList: async (field: string) => m.suggestions(field),
      suggestionsAccept: async (ids: number[], value?: string, confirm?: boolean) => m.acceptSuggestions(ids, value ?? null, confirm === true),
      genresList: none,
      foldersList: none,
      libraryStats: async () => null,
      historyState: async () => ({ can_undo: true, can_redo: false }),
      tagsPending: async () => 0,
      smartLists: none,
      genreModelRefresh: async () => m.modelRefresh(),
      trackWaveform: () => Promise.reject({ code: 'sem-teste' }),
      trackDrop: async () => null,
      cueList: none,
      trackBeatgrid: async () => null,
    },
  };
});

const { mockLibrary } = await import('../dev/mockLibrary');
const gar = await import('./garimpo.svelte');
const { lib } = await import('./library.svelte');

/** Espera o preparo (que roda em segundo plano) acabar. */
const idle = () => vi.waitFor(() => expect(gar.gar.preparing).toEqual([]));

beforeEach(() => {
  prepared.length = 0;
  gar.gar.autoSuggest = true;
  gar.gar.autoplay = false;
  gar.gar.shuffle = false;
  mockLibrary.modelRefresh();
});

describe('Garimpo: sugestões automáticas (spec §12)', () => {
  it('prepara a faixa atual primeiro e depois as próximas, sem as de gênero confirmado', async () => {
    await gar.start('all');
    await idle();
    const [first, ahead] = prepared;
    expect(first!.genre.length).toBeLessThanOrEqual(1);
    expect(ahead?.genre.length ?? 0).toBeLessThanOrEqual(3);
    const confirmed = new Set(gar.gar.queue.filter((r) => r.genre && r.genre_state === 'confirmed').map((r) => r.id));
    for (const id of prepared.flatMap((p) => p.genre)) expect(confirmed.has(id)).toBe(false);
    // Só as quatro primeiras da fila entram no preparo.
    const window = new Set(gar.gar.queue.slice(0, 4).map((r) => r.id));
    for (const id of prepared.flatMap((p) => [...p.genre, ...(p.bpm?.ids ?? [])])) expect(window.has(id)).toBe(true);
  });

  it('só pede BPM das faixas sem BPM, e uma vez só por faixa', async () => {
    await gar.start('all');
    await idle();
    const withoutBpm = new Set(gar.gar.queue.filter((r) => r.bpm == null).map((r) => r.id));
    const asked = prepared.flatMap((p) => p.bpm?.ids ?? []);
    expect(asked.every((id) => withoutBpm.has(id))).toBe(true);
    expect(new Set(asked).size).toBe(asked.length);
  });

  it('a sugestão de gênero já está disponível quando se chega na faixa', async () => {
    await gar.start('no-genre');
    await idle();
    const upcoming = gar.gar.queue.slice(0, 4);
    // Todas as sem gênero e com áudio analisado (a simulação deixa 1 em 17 sem) ganham palpite.
    const withGuess = upcoming.filter((r) => lib.genreSuggestions.some((s) => s.track_id === r.id));
    expect(withGuess.length).toBeGreaterThanOrEqual(upcoming.length - 1);
  });

  it('desligado, não prepara nada', async () => {
    gar.setAutoSuggest(false);
    await gar.start('all');
    gar.next();
    await new Promise((r) => setTimeout(r, 20));
    expect(prepared).toHaveLength(0);
    gar.setAutoSuggest(true);
  });

  it('aceitar o gênero sugerido confirma a faixa e conta na sessão', async () => {
    await gar.start('no-genre');
    await idle();
    const row = gar.current()!;
    const sug = lib.genreSuggestions.find((s) => s.track_id === row.id);
    if (!sug) return; // a faixa atual caiu entre as sem áudio analisado
    await gar.acceptGenreSuggestion();
    expect(gar.current()!.genre_state).toBe('confirmed');
    expect(gar.current()!.genre).toBe(JSON.parse(sug.value_json) as string);
    expect(gar.gar.decisions.at(-1)?.kind).toBe('genre');
  });
});
