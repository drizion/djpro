import { describe, expect, it } from 'vitest';
import { beatsBetween, snapToBeat } from './beatgrid';

describe('beatgrid', () => {
  it('gera os tempos a partir do primeiro tempo, marcando o início do compasso', () => {
    const b = beatsBetween(100, 120, 0, 2100); // 500 ms por tempo
    expect(b.map((x) => x.ms)).toEqual([100, 600, 1100, 1600, 2100]);
    expect(b.map((x) => x.index)).toEqual([0, 1, 2, 3, 0]);
  });

  it('antes do primeiro tempo o compasso continua para trás', () => {
    const b = beatsBetween(1000, 120, 0, 1000);
    expect(b.map((x) => x.ms)).toEqual([0, 500, 1000]);
    expect(b.map((x) => x.index)).toEqual([2, 3, 0]);
  });

  it('sem BPM não há grid', () => {
    expect(beatsBetween(0, 0, 0, 1000)).toEqual([]);
  });

  it('o cue gruda no tempo mais próximo', () => {
    expect(snapToBeat(640, 100, 120)).toBe(600);
    expect(snapToBeat(870, 100, 120)).toBe(1100);
    expect(snapToBeat(10, 400, 120)).toBe(0);
  });
});
