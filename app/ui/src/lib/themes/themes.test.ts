import { describe, expect, it } from 'vitest';
import { TOKENS, contrastIssues, contrastRatio, isTheme } from './index';
import { builtinThemes, estudioEscuro } from './builtin';

describe('temas embutidos', () => {
  it('são válidos e têm todos os tokens', () => {
    for (const t of builtinThemes) {
      expect(isTheme(t), t.id).toBe(true);
      expect(Object.keys(t.colors).sort()).toEqual([...TOKENS].sort());
    }
  });

  it('têm ids únicos e leitura confortável (texto sobre fundo ≥ 4,5:1)', () => {
    expect(new Set(builtinThemes.map((t) => t.id)).size).toBe(builtinThemes.length);
    for (const t of builtinThemes) {
      expect(contrastIssues(t), t.id).toEqual([]);
    }
  });
});

describe('isTheme', () => {
  it('rejeita cores inválidas, tokens faltando e formas erradas', () => {
    expect(isTheme({ ...estudioEscuro, colors: { ...estudioEscuro.colors, accent: 'laranja' } })).toBe(false);
    const { accent: _omit, ...rest } = estudioEscuro.colors;
    expect(isTheme({ ...estudioEscuro, colors: rest })).toBe(false);
    expect(isTheme({ ...estudioEscuro, base: 'meio' })).toBe(false);
    expect(isTheme(null)).toBe(false);
    expect(isTheme('texto')).toBe(false);
  });

  it('sobrevive a uma ida e volta por JSON', () => {
    expect(isTheme(JSON.parse(JSON.stringify(estudioEscuro)))).toBe(true);
  });
});

describe('contraste', () => {
  it('preto sobre branco é 21:1 e cores iguais, 1:1', () => {
    expect(contrastRatio('#000000', '#FFFFFF')).toBeCloseTo(21, 0);
    expect(contrastRatio('#336699', '#336699')).toBeCloseTo(1, 5);
  });

  it('avisa quando o texto some no fundo', () => {
    const bad = { ...estudioEscuro, colors: { ...estudioEscuro.colors, text: '#1A1C21' } };
    expect(contrastIssues(bad).map((i) => i.pair)).toContain('text-bg');
  });
});
