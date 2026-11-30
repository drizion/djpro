import { beforeEach, describe, expect, it } from 'vitest';
import { LIMITS, fit, layout, maxWidth, resetLayout, setWaveDetail, setWidth, toggle } from './layout.svelte';

describe('layout da biblioteca', () => {
  beforeEach(resetLayout);

  it('respeita mínimo e máximo de cada painel', () => {
    setWidth('inspector', 5000, 3000);
    expect(layout.inspector).toBe(LIMITS.inspector.max);
    setWidth('inspector', 10, 3000);
    expect(layout.inspector).toBe(LIMITS.inspector.min);
    setWaveDetail(9999);
    expect(layout.waveDetail).toBe(LIMITS.waveDetail.max);
  });

  it('nunca deixa a coluna central menor que o mínimo', () => {
    const total = 1000;
    setWidth('inspector', 560, total);
    const centro = total - layout.sidebar - layout.inspector - 2 * 6;
    expect(centro).toBeGreaterThanOrEqual(LIMITS.mainMin);
  });

  it('painel oculto libera o espaço para o outro', () => {
    const com = maxWidth('inspector', 900);
    toggle('sidebar');
    expect(maxWidth('inspector', 900)).toBeGreaterThanOrEqual(com);
    expect(layout.show.sidebar).toBe(false);
  });

  it('encolhe os painéis quando a janela diminui', () => {
    fit(1000);
    expect(layout.sidebar + layout.inspector + LIMITS.mainMin + 12).toBeLessThanOrEqual(1000);
  });

  it('em janela muito estreita, os painéis ficam no mínimo (sem quebrar)', () => {
    fit(600);
    expect(layout.sidebar).toBe(LIMITS.sidebar.min);
    expect(layout.inspector).toBe(LIMITS.inspector.min);
  });
});
