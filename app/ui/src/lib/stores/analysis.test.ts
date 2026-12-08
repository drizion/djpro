import { beforeEach, describe, expect, it, vi } from 'vitest';

const signatureStart = vi.fn();
vi.mock('../ipc', () => ({
  ipc: { signatureStart: (s?: number[]) => signatureStart(s), signatureCancel: vi.fn() },
  isIpcError: (e: unknown) => typeof e === 'object' && e !== null && 'code' in e,
  onSignatureEvents: vi.fn(async () => () => {}),
}));
vi.mock('../i18n', () => ({ tError: (c: string) => c }));
// A fila de processos tem testes próprios (jobs.test.ts): aqui o pedido começa na hora.
vi.mock('./jobs.svelte', () => ({ enqueue: (_kind: string, start: () => Promise<void>) => start(), isBusy: () => false }));
vi.mock('./toast.svelte', () => ({ toast: vi.fn() }));

const store = new Map<string, string>();
vi.stubGlobal('localStorage', {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => void store.set(k, v),
});

const { analysis, maybeAutoAnalyze, setAutoAnalyze, startAnalysis } = await import('./analysis.svelte');

describe('análise do som', () => {
  beforeEach(() => {
    signatureStart.mockReset();
    signatureStart.mockResolvedValue(undefined);
    analysis.progress = null;
    analysis.auto = null;
    store.clear();
  });

  it('sem escolha do DJ, nada roda sozinho', async () => {
    maybeAutoAnalyze();
    await Promise.resolve();
    expect(signatureStart).not.toHaveBeenCalled();
  });

  it('com a análise automática ligada, analisa tudo', async () => {
    setAutoAnalyze(true);
    expect(store.get('djpro.autoAnalyze')).toBe('on');
    maybeAutoAnalyze();
    await vi.waitFor(() => expect(signatureStart).toHaveBeenCalledWith(undefined));
  });

  it('desligada, não roda ao entrar faixas novas', async () => {
    setAutoAnalyze(false);
    expect(store.get('djpro.autoAnalyze')).toBe('off');
    maybeAutoAnalyze();
    await Promise.resolve();
    expect(signatureStart).not.toHaveBeenCalled();
  });

  it('passa as pastas escolhidas e não começa outra análise por cima', async () => {
    await startAnalysis([3, 5]);
    expect(signatureStart).toHaveBeenCalledWith([3, 5]);
    await startAnalysis([3, 5]);
    expect(signatureStart).toHaveBeenCalledTimes(1);
  });

  it('se o backend recusa, o andamento é limpo', async () => {
    signatureStart.mockRejectedValue({ code: 'io' });
    await startAnalysis();
    expect(analysis.progress).toBeNull();
  });

  it('"scan-running" mantém o andamento (já há análise em curso)', async () => {
    signatureStart.mockRejectedValue({ code: 'scan-running' });
    await startAnalysis();
    expect(analysis.progress).not.toBeNull();
  });
});
