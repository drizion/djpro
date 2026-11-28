import { describe, expect, it } from 'vitest';
import { contrastRatio } from './index';
import { builtinThemes } from './builtin';

describe('temas embutidos', () => {
  it.each(builtinThemes)('$id tem texto legível (WCAG AA)', (theme) => {
    expect(contrastRatio(theme.colors.text, theme.colors.bg)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(theme.colors['text-muted'], theme.colors.bg)).toBeGreaterThanOrEqual(4.5);
  });
});
