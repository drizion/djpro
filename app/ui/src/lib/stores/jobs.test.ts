import { beforeEach, describe, expect, it, vi } from 'vitest';

type Handlers = Record<string, (...a: never[]) => void>;
const handlers: Record<string, Handlers> = {};
const cancels = { bpm: vi.fn(async () => {}), pendrive: vi.fn(async () => {}) };

// Cada `onXEvents` guarda os ouvintes para o teste disparar os eventos do backend.
const listener = (name: string) => async (h: Handlers) => {
  handlers[name] = h;
  return () => {};
};
vi.mock('../ipc', () => ({
  ipc: {
    scanCancel: vi.fn(),
    bpmCancel: () => cancels.bpm(),
    keyCancel: vi.fn(),
    energyCancel: vi.fn(),
    signatureCancel: vi.fn(),
    duplicatesApplyCancel: vi.fn(),
    convertCancel: vi.fn(),
    exportCancel: vi.fn(),
    tagsCancel: vi.fn(),
    artworkCancel: vi.fn(),
    pendriveCancel: () => cancels.pendrive(),
  },
  onScanEvents: (h: Handlers) => listener('scan')(h),
  onBpmEvents: (h: Handlers) => listener('bpm')(h),
  onKeyEvents: (h: Handlers) => listener('key')(h),
  onEnergyEvents: (h: Handlers) => listener('energy')(h),
  onSignatureEvents: (h: Handlers) => listener('signature')(h),
  onDuplicatesEvents: (h: Handlers) => listener('duplicates')(h),
  onConvertEvents: (h: Handlers) => listener('convert')(h),
  onExportEvents: (h: Handlers) => listener('export')(h),
  onPendriveEvents: (h: Handlers) => listener('pendrive')(h),
  onTagsProgress: async (h: (p: unknown) => void) => {
    handlers.tags = { progress: h as never };
    return () => {};
  },
  onArtworkProgress: async (h: (p: unknown) => void) => {
    handlers.artworkProgress = { progress: h as never };
    return () => {};
  },
  onArtworkDone: async (h: (p: unknown) => void) => {
    handlers.artworkDone = { done: h as never };
    return () => {};
  },
}));

const store = await import('./jobs.svelte');
const { jobs } = store;
await store.startJobs();

const call = (name: string, fn: string, payload?: unknown) => (handlers[name]![fn] as (p?: unknown) => void)(payload);
const progress = (done: number, total: number | null) => ({ done, total, stage_key: 'job' });

describe('fila de processos', () => {
  beforeEach(() => {
    jobs.list = [];
    cancels.bpm.mockClear();
    cancels.pendrive.mockClear();
  });

  it('cria o trabalho no primeiro andamento e atualiza o mesmo depois', () => {
    call('bpm', 'progress', progress(10, 100));
    call('bpm', 'progress', progress(40, 100));
    expect(jobs.list).toHaveLength(1);
    expect(jobs.list[0]).toMatchObject({ kind: 'bpm', status: 'running', done: 40, total: 100 });
    expect(store.runningCount()).toBe(1);
    expect(store.fraction(jobs.list[0]!)).toBeCloseTo(0.4);
  });

  it('resolver duplicatas em massa é pesado: espera a vez e guarda o resumo', () => {
    call('duplicates', 'progress', progress(2, 10));
    call('duplicates', 'done', {
      trashed: 7,
      resolved: 4,
      failed: [{ id: 1, code: 'changed' }],
      skipped: [{ key: 'k', reason: 'keep-corrupt' }],
      canceled: false,
    });
    expect(jobs.list[0]).toMatchObject({
      kind: 'duplicates',
      status: 'done',
      failures: 2,
      summary: { key: 'queue-done-duplicates', args: { count: 7, groups: 4 } },
    });
    expect(store.HEAVY).toContain('duplicates');
  });

  it('guarda o resultado quando termina e deixa de contar como em andamento', () => {
    call('bpm', 'progress', progress(5, 5));
    call('bpm', 'done', { analyzed: 5, failed: 1, canceled: false });
    const job = jobs.list[0]!;
    expect(job).toMatchObject({ status: 'done', failures: 1, summary: { key: 'queue-done-bpm', args: { count: 5 } } });
    expect(job.endedAt).not.toBeNull();
    expect(store.runningCount()).toBe(0);
  });

  it('marca como cancelado quando o backend avisa que parou', () => {
    call('key', 'progress', progress(2, 10));
    call('key', 'done', { analyzed: 2, failed: 0, canceled: true });
    expect(jobs.list[0]!.status).toBe('canceled');
  });

  it('registra a falha do trabalho inteiro com o código do erro', () => {
    call('export', 'progress', progress(1, 10));
    call('export', 'failed', { code: 'io', detail: 'x' });
    expect(jobs.list[0]).toMatchObject({ status: 'failed', error: 'io' });
  });

  it('trabalho que termina sem andamento aparece mesmo assim', () => {
    call('convert', 'done', { converted: 3, failed: [{ id: 1, code: 'x' }], canceled: false });
    expect(jobs.list[0]).toMatchObject({ kind: 'convert', status: 'done', failures: 1 });
  });

  it('um novo trabalho do mesmo tipo vira outra linha, sem apagar o resultado anterior', () => {
    call('bpm', 'done', { analyzed: 1, failed: 0, canceled: false });
    call('bpm', 'progress', progress(1, 9));
    expect(jobs.list.map((j) => j.status)).toEqual(['done', 'running']);
  });

  it('cancelar chama o comando do backend uma única vez e espera o aviso de fim', async () => {
    call('bpm', 'progress', progress(1, 9));
    await store.cancelJob('bpm');
    await store.cancelJob('bpm');
    expect(cancels.bpm).toHaveBeenCalledTimes(1);
    expect(jobs.list[0]).toMatchObject({ status: 'running', canceling: true });
    call('bpm', 'done', { analyzed: 1, failed: 0, canceled: true });
    expect(jobs.list[0]).toMatchObject({ status: 'canceled', canceling: false });
  });

  it('prévia e aplicação do pendrive são trabalhos distintos', () => {
    call('pendrive', 'progress', progress(5, 10));
    call('pendrive', 'plan', { added: 3, replaced: 1, trash: 0 });
    call('pendrive', 'applyProgress', { phase: 'audio', done: 2, total: 8, bytes_done: 0, bytes_total: 0 });
    const kinds = jobs.list.map((j) => `${j.kind}:${j.status}`);
    expect(kinds).toEqual(['pendrive-plan:done', 'pendrive-apply:running']);
    expect(jobs.list[1]!.stage).toEqual({ key: 'pda-step-audio' });
    call('pendrive', 'failed', { code: 'io', detail: '', items: [] });
    expect(jobs.list[1]).toMatchObject({ status: 'failed', error: 'io' });
  });

  it('gravação de tags termina quando a tela avisa o relatório', () => {
    handlers.tags!.progress!({ done: 3, total: 10, failed: 0, file: 'a.mp3' } as never);
    expect(jobs.list[0]).toMatchObject({ kind: 'tags', done: 3, detail: 'a.mp3' });
    store.finishTags({ written: 8, unchanged: 1, failed: [{ id: 1, code: 'io' }], canceled: false, total: 10 } as never);
    expect(jobs.list[0]).toMatchObject({ status: 'done', failures: 1, summary: { args: { count: 9 } } });
  });

  it('dispensa um trabalho, limpa os concluídos e guarda só os mais recentes', () => {
    call('bpm', 'progress', progress(1, 9));
    for (let i = 0; i < store.MAX_FINISHED + 5; i++) call('key', 'done', { analyzed: i, failed: 0, canceled: false });
    expect(jobs.list.filter((j) => j.status !== 'running')).toHaveLength(store.MAX_FINISHED);
    store.dismissJob(jobs.list[0]!.id);
    expect(jobs.list).toHaveLength(store.MAX_FINISHED);
    store.clearFinished();
    expect(jobs.list.map((j) => j.status)).toEqual([]);
  });

  it('formata a duração', () => {
    expect(store.formatDuration(0)).toBe('0:00');
    expect(store.formatDuration(65_000)).toBe('1:05');
    expect(store.formatDuration(3_725_000)).toBe('1:02:05');
  });

  describe('fila de processos pesados', () => {
    const starter = () => vi.fn(async () => {});

    it('o primeiro começa na hora e o segundo espera a vez', async () => {
      const bpm = starter();
      const sig = starter();
      await store.enqueue('bpm', bpm);
      await store.enqueue('signature', sig);
      expect(bpm).toHaveBeenCalledTimes(1);
      expect(sig).not.toHaveBeenCalled();
      expect(jobs.list.map((j) => `${j.kind}:${j.status}`)).toEqual(['bpm:running', 'signature:queued']);
      expect(store.isBusy('signature')).toBe(true);
    });

    it('quando o pesado termina, o próximo da fila começa sozinho', async () => {
      const sig = starter();
      await store.enqueue('bpm', starter());
      await store.enqueue('signature', sig);
      call('bpm', 'done', { analyzed: 2, failed: 0, canceled: false });
      expect(sig).toHaveBeenCalledTimes(1);
      expect(jobs.list.map((j) => `${j.kind}:${j.status}`)).toEqual(['bpm:done', 'signature:running']);
    });

    it('cancelar o que roda também libera a vez do próximo', async () => {
      const key = starter();
      await store.enqueue('bpm', starter());
      await store.enqueue('key', key);
      call('bpm', 'done', { analyzed: 0, failed: 0, canceled: true });
      expect(key).toHaveBeenCalledTimes(1);
      expect(jobs.list[0]!.status).toBe('canceled');
    });

    it('tirar da fila antes de começar não chama o backend', async () => {
      const key = starter();
      await store.enqueue('bpm', starter());
      await store.enqueue('key', key);
      store.cancelQueued(jobs.list[1]!.id);
      call('bpm', 'done', { analyzed: 1, failed: 0, canceled: false });
      expect(key).not.toHaveBeenCalled();
      expect(jobs.list[1]!.status).toBe('canceled');
    });

    it('se o início do que esperava falha, ele vira falha e a fila segue', async () => {
      const energy = starter();
      await store.enqueue('bpm', starter());
      await store.enqueue('key', async () => {
        throw { code: 'io' };
      });
      await store.enqueue('energy', energy);
      call('bpm', 'done', { analyzed: 1, failed: 0, canceled: false });
      await Promise.resolve();
      await Promise.resolve();
      expect(energy).toHaveBeenCalledTimes(1);
      expect(jobs.list.some((j) => j.kind === 'key' && j.status === 'failed' && j.error === 'io')).toBe(true);
    });

    it('se o backend recusa o início de quem começou na hora, o erro volta e a fila anda', async () => {
      await expect(
        store.enqueue('bpm', async () => {
          throw { code: 'scan-running' };
        }),
      ).rejects.toMatchObject({ code: 'scan-running' });
      expect(jobs.list).toHaveLength(0);
    });

    it('trabalho que não é pesado não entra na fila', async () => {
      const run = starter();
      await store.enqueue('bpm', starter());
      await store.enqueue('convert', run);
      expect(run).toHaveBeenCalledTimes(1);
    });
  });
});
