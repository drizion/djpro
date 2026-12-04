import { describe, expect, it } from 'vitest';
import { needsResync, nextVersion, toReference, toVersion, versionLetter } from './abcompare';

describe('comparar A/B', () => {
  it('converte posições entre a referência e a versão', () => {
    expect(toVersion(10_000, 250)).toBe(10_250);
    expect(toVersion(100, -2_000)).toBe(0);
    expect(toReference(10_250, 250)).toBe(10_000);
  });

  it('reposiciona a versão só quando ela se afastou do ponto alinhado', () => {
    // A tocando em 10 s (offset 0); B tem 2 s de silêncio a mais no começo.
    expect(needsResync(10_000, 0, 12_010, 2_000)).toBeNull();
    expect(needsResync(10_000, 0, 11_500, 2_000)).toBe(12_000);
  });

  it('alterna em ciclo e nomeia as versões', () => {
    expect(nextVersion(0, 3)).toBe(1);
    expect(nextVersion(2, 3)).toBe(0);
    expect(nextVersion(0, 0)).toBe(0);
    expect([0, 1, 2].map(versionLetter)).toEqual(['A', 'B', 'C']);
  });
});
