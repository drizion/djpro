import { describe, expect, it } from 'vitest';
import { activeCount, bpmBounds, bpmRangeOf, CAMELOT_KEYS, minRating, parseNum, ratingsFrom } from './filters';

describe('filtros da barra', () => {
  it('lê números com vírgula ou ponto', () => {
    expect(parseNum('124,5')).toBe(124.5);
    expect(parseNum(' 128 ')).toBe(128);
    expect(parseNum('')).toBeNull();
    expect(parseNum('abc')).toBeNull();
  });

  it('faixa de BPM aceita extremo aberto e vai e volta', () => {
    expect(bpmRangeOf(null, null)).toEqual([]);
    expect(bpmRangeOf(124, 128)).toEqual([[124, 128]]);
    expect(bpmBounds(bpmRangeOf(130, null))).toEqual({ min: 130, max: null });
    expect(bpmBounds(bpmRangeOf(null, 100))).toEqual({ min: null, max: 100 });
    expect(bpmBounds([[1, 2], [3, 4]])).toBeNull();
    expect(bpmBounds(undefined)).toBeNull();
  });

  it('nota mínima gera de n a 5', () => {
    expect(ratingsFrom(4)).toEqual([4, 5]);
    expect(ratingsFrom(0)).toEqual([]);
    expect(minRating([5, 4])).toBe(4);
    expect(minRating([])).toBe(0);
    expect(minRating([1, 3])).toBeNull();
  });

  it('conta os grupos ligados', () => {
    expect(activeCount({})).toBe(0);
    expect(activeCount({ bpm_ranges: [[120, 128]], keys: ['8A'], energy: [6, 10] })).toBe(3);
  });

  it('círculo de Camelot tem 24 tons', () => {
    expect(CAMELOT_KEYS).toHaveLength(24);
    expect(CAMELOT_KEYS[0]).toBe('1A');
    expect(CAMELOT_KEYS[23]).toBe('12B');
  });
});
