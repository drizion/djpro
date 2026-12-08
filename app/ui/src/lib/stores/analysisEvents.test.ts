import { beforeEach, describe, expect, it, vi } from 'vitest';

const store = new Map<string, string>();
vi.stubGlobal('localStorage', {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => void store.set(k, v),
  removeItem: (k: string) => void store.delete(k),
});

type Handlers = Record<string, (...a: never[]) => void>;
const handlers: Record<string, Handlers> = {};
const cancels = { bpm: vi.fn(async (): Promise<boolean | null> => true) };

const listener = (name: string) => async (h: Handlers) => {
  handlers[name] = h;
  return () => {};
};
vi.mock('../ipc', () => ({
  ipc: {
    bpmCancel: () => cancels.bpm(),
    keyCancel: vi.fn(async () => true),
    energyCancel: vi.fn(async () => true),
    suggestionsList: vi.fn(async () => []),
  },
  isIpcError: () => false,
  artworkThumbUrl: () => '',
  onBpmEvents: (h: Handlers) => listener('bpm')(h),
  onKeyEvents: (h: Handlers) => listener('key')(h),
  onEnergyEvents: (h: Handlers) => listener('energy')(h),
  onTagsProgress: async () => () => {},
}));
vi.mock('./jobs.svelte', () => ({ finishJob: vi.fn(), finishTags: vi.fn() }));
vi.mock('./toast.svelte', () => ({ toast: vi.fn() }));

const { lib, startAnalysisEvents, cancelAnalysisJob } = await import('./library.svelte');
const { finishJob } = await import('./jobs.svelte');

describe('avisos de análise ligados desde a abertura do app', () => {
  beforeEach(() => {
    lib.bpmJob = null;
    vi.mocked(finishJob).mockClear();
  });

  it('o fim do BPM limpa o estado mesmo sem a Biblioteca aberta', async () => {
    await startAnalysisEvents();
    lib.bpmJob = { done: 3, total: 10 };
    handlers.bpm!.done!({ analyzed: 3, failed: 0, canceled: true } as never);
    await Promise.resolve();
    expect(lib.bpmJob).toBeNull();
  });

  it('cancelar sem nada rodando no backend corrige a interface', async () => {
    lib.bpmJob = { done: 0, total: 0 };
    cancels.bpm.mockResolvedValueOnce(false);
    await cancelAnalysisJob('bpm');
    expect(lib.bpmJob).toBeNull();
    expect(finishJob).toHaveBeenCalledWith('bpm', 'canceled');
  });

  it('cancelar com análise rodando espera o aviso de fim do backend', async () => {
    lib.bpmJob = { done: 1, total: 10 };
    await cancelAnalysisJob('bpm');
    expect(lib.bpmJob).toEqual({ done: 1, total: 10 });
    expect(finishJob).not.toHaveBeenCalled();
  });
});
