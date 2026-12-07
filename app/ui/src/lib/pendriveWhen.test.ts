import { describe, expect, it } from 'vitest';
import { whenParts } from './pendriveWhen';

// Hora local (qualquer fuso): monta o instante UTC a partir de uma data local.
const utc = (y: number, m: number, d: number, h: number, min: number): string =>
  new Date(y, m - 1, d, h, min, 0).toISOString().replace(/\.\d{3}Z$/, 'Z');

describe('quando foi a última aplicação', () => {
  const now = new Date(2026, 11, 7, 12, 0, 0);

  it('hoje e ontem mostram só a hora local', () => {
    expect(whenParts(utc(2026, 12, 7, 9, 5), now)).toEqual({ kind: 'today', time: '09:05' });
    expect(whenParts(utc(2026, 12, 6, 22, 10), now)).toEqual({ kind: 'yesterday', time: '22:10' });
  });

  it('antes de ontem mostra a data com a hora', () => {
    expect(whenParts(utc(2026, 11, 28, 18, 30), now)).toEqual({ kind: 'date', date: '2026-11-28', time: '18:30' });
  });

  it('virada de mês: ontem é o último dia do mês anterior', () => {
    const first = new Date(2026, 11, 1, 8, 0, 0);
    expect(whenParts(utc(2026, 11, 30, 23, 0), first)).toEqual({ kind: 'yesterday', time: '23:00' });
  });

  it('registro antigo, só com data, não inventa hora', () => {
    expect(whenParts('2026-12-06', now)).toEqual({ kind: 'date', date: '2026-12-06', time: null });
  });

  it('texto inválido vira nulo', () => {
    expect(whenParts('ontem', now)).toBeNull();
    expect(whenParts('2026-13-45T99:99:99Z', now)).toBeNull();
  });
});
