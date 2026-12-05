import { beforeEach, describe, expect, it, vi } from 'vitest';

// O store usa localStorage e a camada IPC (Tauri): aqui o IPC é o backend simulado do `?mock`.
vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {} });
vi.stubGlobal('cancelAnimationFrame', () => {});
vi.stubGlobal('requestAnimationFrame', () => 0);

vi.mock('../ipc', async (orig) => {
  const actual = await orig<typeof import('../ipc')>();
  const { mockLibrary: m } = await import('../dev/mockLibrary');
  const none = async () => [];
  return {
    ...actual,
    ipc: {
      ...actual.ipc,
      genreModelStatus: async () => m.modelStatus(),
      genreModelRefresh: async () => m.modelRefresh(),
      genreTrainQueue: async (exclude: number[], focus?: [string, string] | null) => m.trainQueue(exclude, focus ?? null),
      genreTrainCard: async (id: number) => m.trainCard(id),
      genreUntrain: async (ids: number[]) => m.untrain(ids),
      genreForget: async (genre: number) => m.forget(genre),
      genreConfirm: async (ids: number[]) => m.setGenreState(ids, 'confirmed'),
      genreDoubt: async (ids: number[]) => m.setGenreState(ids, 'doubtful'),
      tracksUpdate: async (ids: number[], edits: Parameters<typeof m.update>[1]) => m.update(ids, edits),
      historyUndo: async () => m.undo(),
      historyRedo: async () => m.redo(),
      trackWaveform: () => Promise.reject({ code: 'sem-teste' }),
      cueList: none,
      trackBeatgrid: async () => null,
      genresList: none,
      foldersList: none,
      libraryStats: async () => null,
      historyState: async () => ({ can_undo: true, can_redo: false }),
      tagsPending: async () => 0,
      suggestionsList: none,
      smartLists: none,
    },
  };
});

const { mockLibrary } = await import('../dev/mockLibrary');
const store = await import('./genreTrain.svelte');
const { train } = store;

beforeEach(() => {
  train.skipped = [];
  train.last = null;
});

describe('Treinar gênero (spec §11.2.3)', () => {
  it('o lote só traz faixas ainda não confirmadas, com o motivo da escolha', async () => {
    await store.startBatch(null);
    expect(train.items.length).toBeGreaterThan(0);
    expect(train.items.length).toBeLessThanOrEqual(20);
    expect(train.items.every((i) => i.row.genre_state !== 'confirmed')).toBe(true);
    expect(train.items.every((i) => ['seed', 'disagree', 'uncertain'].includes(i.why))).toBe(true);
    // Nenhum gênero domina o lote.
    const per = new Map<string, number>();
    for (const i of train.items) per.set(i.row.genre ?? '', (per.get(i.row.genre ?? '') ?? 0) + 1);
    expect(Math.max(...per.values())).toBeLessThanOrEqual(10);
  });

  it('confirmar o gênero ensina: vira confirmado e o contador do painel sobe na hora', async () => {
    await store.startBatch(null);
    const row = store.current()!.row;
    const before = train.status!.confirmed;
    await store.keepCurrent();
    expect(mockLibrary.query({ view: 'all', genre: null, folder: null, search: '', sort: 'artist', descending: false, offset: 0, limit: 5000 }).rows.find((r) => r.id === row.id)?.genre_state).toBe('confirmed');
    await vi.waitFor(() => expect(train.status!.confirmed).toBe(before + 1));
    expect(train.decided).toBe(1);
  });

  it('pular não muda nada, não conta e a faixa não volta no lote seguinte', async () => {
    await store.startBatch(null);
    const row = store.current()!.row;
    store.skip();
    expect(train.decided).toBe(0);
    expect(train.skipped).toContain(row.id);
    await store.startBatch(null);
    expect(train.items.some((i) => i.row.id === row.id)).toBe(false);
  });

  it('desfazer volta à faixa anterior e reverte a edição', async () => {
    await store.startBatch(null);
    const first = store.current()!.row;
    await store.chooseGenre('Funk');
    expect(store.current()!.row.id).not.toBe(first.id);
    await store.undoLast();
    expect(store.current()!.row.id).toBe(first.id);
    expect(train.decided).toBe(0);
    expect(train.items[0]!.row.genre_state).toBe(first.genre_state);
  });

  it('o acerto só muda quando o modelo é refeito, ao fim do lote', async () => {
    await store.startBatch(null);
    const base = train.base;
    const n = train.items.length;
    for (let i = 0; i < n; i++) await store.keepCurrent();
    await vi.waitFor(() => expect(train.done).toBe(true));
    await vi.waitFor(() => expect(train.refreshing).toBe(false));
    expect(train.decided).toBe(n);
    expect(store.gain()).toBe(Math.round((train.status!.accuracy - (base ?? 0)) * 100));
  });
});
