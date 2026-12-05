import { describe, expect, it } from 'vitest';
import { placeMenu, stepIndex, tidy, type MenuItem } from './contextmenu';

const run = (): void => {};
const view = { width: 1000, height: 700 };
const size = { width: 240, height: 200 };

describe('menu de contexto', () => {
  it('abre junto ao cursor quando cabe', () => {
    expect(placeMenu(100, 100, size, view)).toEqual({ left: 100, top: 100 });
  });

  it('abre para a esquerda e para cima quando não cabe', () => {
    expect(placeMenu(900, 650, size, view)).toEqual({ left: 660, top: 450 });
  });

  it('nunca sai da janela', () => {
    const p = placeMenu(5, 5, { width: 2000, height: 2000 }, view);
    expect(p.left).toBeGreaterThanOrEqual(8);
    expect(p.top).toBeGreaterThanOrEqual(8);
  });

  it('navega pulando separadores e itens desabilitados, com volta', () => {
    const items: MenuItem[] = [
      { label: 'a', run },
      { kind: 'separator' },
      { label: 'b', disabled: true, run },
      { label: 'c', run },
    ];
    expect(stepIndex(items, -1, 1)).toBe(0);
    expect(stepIndex(items, 0, 1)).toBe(3);
    expect(stepIndex(items, 3, 1)).toBe(0);
    expect(stepIndex(items, 0, -1)).toBe(3);
    expect(stepIndex([{ kind: 'separator' }], -1, 1)).toBe(-1);
  });

  it('limpa separadores soltos e itens falsos', () => {
    const out = tidy([{ kind: 'separator' }, { label: 'a', run }, false, { kind: 'separator' }, { kind: 'separator' }, { label: 'b', run }, { kind: 'separator' }]);
    expect(out.map((i) => i.kind ?? 'item')).toEqual(['item', 'separator', 'item']);
  });
});
