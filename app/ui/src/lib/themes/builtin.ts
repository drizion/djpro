import type { Theme } from './index';

const radius = { sm: 4, md: 6, lg: 10 };
const font = { ui: 'Inter Tight', mono: 'JetBrains Mono' };

/** Tema padrão (spec §15.2). Valores idênticos ao protótipo no Penpot. */
export const estudioEscuro: Theme = {
  id: 'estudio-escuro',
  name: 'tema-estudio-escuro',
  base: 'dark',
  radius,
  font,
  colors: {
    bg: '#0E0F12',
    'surface-1': '#16181D',
    'surface-2': '#1E2128',
    'surface-3': '#262A33',
    border: '#2A2E37',
    text: '#E7E9EE',
    'text-muted': '#8A90A0',
    'text-dim': '#5A6070',
    accent: '#FF6A1A',
    'accent-contrast': '#0E0F12',
    success: '#3DDC84',
    warning: '#FFC043',
    danger: '#FF4D5E',
    rating: '#FFC043',
    'waveform-low': '#2E7CF6',
    'waveform-mid': '#F2A93B',
    'waveform-high': '#F4F4F4',
    playhead: '#FFFFFF',
    'format-aiff': '#7C5CFF',
  },
};

export const builtinThemes: Theme[] = [estudioEscuro];
