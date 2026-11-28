/**
 * Temas (spec §15.2). Componentes usam SÓ variáveis CSS (`var(--accent)`), nunca cores fixas.
 * Um tema é um conjunto de tokens; `applyTheme` publica os tokens como variáveis no :root.
 * O mesmo formato é usado nos arquivos `.djprotheme` (JSON) importados pelo usuário.
 */

export type ThemeColors = {
  bg: string;
  'surface-1': string;
  'surface-2': string;
  'surface-3': string;
  border: string;
  text: string;
  'text-muted': string;
  'text-dim': string;
  accent: string;
  'accent-contrast': string;
  success: string;
  warning: string;
  danger: string;
  rating: string;
  'waveform-low': string;
  'waveform-mid': string;
  'waveform-high': string;
  playhead: string;
  'format-aiff': string;
};

export type Theme = {
  id: string;
  /** Chave i18n do nome (temas embutidos) ou nome livre (temas do usuário). */
  name: string;
  base: 'dark' | 'light';
  colors: ThemeColors;
  radius: { sm: number; md: number; lg: number };
  font: { ui: string; mono: string };
};

export function applyTheme(theme: Theme, root: HTMLElement = document.documentElement): void {
  for (const [k, v] of Object.entries(theme.colors)) root.style.setProperty(`--${k}`, v);
  root.style.setProperty('--radius-sm', `${theme.radius.sm}px`);
  root.style.setProperty('--radius-md', `${theme.radius.md}px`);
  root.style.setProperty('--radius-lg', `${theme.radius.lg}px`);
  root.style.setProperty('--font-ui', `'${theme.font.ui}', system-ui, sans-serif`);
  root.style.setProperty('--font-mono', `'${theme.font.mono}', ui-monospace, monospace`);
  root.style.colorScheme = theme.base;
  root.dataset.theme = theme.id;
}

/** Contraste WCAG entre duas cores hex (usado pelo editor de paleta). */
export function contrastRatio(a: string, b: string): number {
  const lum = (hex: string) => {
    const n = parseInt(hex.replace('#', ''), 16);
    const ch = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => {
      const s = c / 255;
      return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    }) as [number, number, number];
    return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
  };
  const [l1, l2] = [lum(a), lum(b)].sort((x, y) => y - x) as [number, number];
  return (l1 + 0.05) / (l2 + 0.05);
}
