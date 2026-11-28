import { describe, expect, it, vi } from 'vitest';

// O store importa a camada IPC, que depende do Tauri; aqui só testamos funções puras.
vi.mock('../ipc', () => ({ ipc: {}, isIpcError: () => false, onScanEvents: vi.fn() }));

const { fraction } = await import('./scan.svelte');

describe('fraction', () => {
  it('é nula enquanto o total é desconhecido', () => {
    expect(fraction(null)).toBeNull();
    expect(fraction({ done: 10, total: null, stage_key: 'x' })).toBeNull();
  });

  it('limita a 1', () => {
    expect(fraction({ done: 5, total: 10, stage_key: 'x' })).toBe(0.5);
    expect(fraction({ done: 12, total: 10, stage_key: 'x' })).toBe(1);
  });
});
