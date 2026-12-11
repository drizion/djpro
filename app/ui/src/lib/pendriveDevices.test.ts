import { describe, expect, it } from 'vitest';
import { DEVICES_KEY, loadDevices, saveDevices, toggleDevice } from './pendriveDevices';

const mem = (v: string | null): Pick<Storage, 'getItem'> => ({ getItem: () => v });

describe('aparelhos escolhidos', () => {
  it('sem escolha salva, usa "todos os aparelhos"', () => {
    expect(loadDevices(mem(null))).toEqual(['todos']);
  });

  it('lê a escolha salva, inclusive vazia', () => {
    expect(loadDevices(mem('["cdj-2000","xdj-rx2"]'))).toEqual(['cdj-2000', 'xdj-rx2']);
    expect(loadDevices(mem('[]'))).toEqual([]);
  });

  it('valor inválido volta ao padrão', () => {
    expect(loadDevices(mem('{'))).toEqual(['todos']);
    expect(loadDevices(mem('[1,2]'))).toEqual(['todos']);
  });

  it('grava com a chave certa', () => {
    const saved: Record<string, string> = {};
    saveDevices(['cdj-3000'], { setItem: (k, v) => void (saved[k] = v) });
    expect(saved[DEVICES_KEY]).toBe('["cdj-3000"]');
  });

  it('liga e desliga mantendo a ordem da tabela', () => {
    const order = ['todos', 'cdj-2000', 'cdj-3000'];
    expect(toggleDevice(['cdj-3000'], 'cdj-2000', order)).toEqual(['cdj-2000', 'cdj-3000']);
    expect(toggleDevice(['cdj-2000', 'cdj-3000'], 'cdj-2000', order)).toEqual(['cdj-3000']);
  });
});
