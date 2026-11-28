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

/** Para uso em ambientes claros (cabine de dia, estúdio com janela). */
export const estudioClaro: Theme = {
  id: 'estudio-claro',
  name: 'tema-estudio-claro',
  base: 'light',
  radius,
  font,
  colors: {
    bg: '#F4F5F8',
    'surface-1': '#FFFFFF',
    'surface-2': '#ECEEF3',
    'surface-3': '#E1E4EB',
    border: '#D2D6E0',
    text: '#16181D',
    'text-muted': '#4F566A',
    'text-dim': '#7B8296',
    accent: '#E8500A',
    'accent-contrast': '#FFFFFF',
    success: '#16A34A',
    warning: '#B45309',
    danger: '#DC2626',
    rating: '#D97706',
    'waveform-low': '#1D4ED8',
    'waveform-mid': '#D97706',
    'waveform-high': '#334155',
    playhead: '#16181D',
    'format-aiff': '#6D28D9',
  },
};

/** Contraste máximo e cores vivas, para leitura difícil (palco escuro, telas ruins). */
export const altoContraste: Theme = {
  id: 'alto-contraste',
  name: 'tema-alto-contraste',
  base: 'dark',
  radius,
  font,
  colors: {
    bg: '#000000',
    'surface-1': '#0B0B0B',
    'surface-2': '#161616',
    'surface-3': '#222222',
    border: '#5C5C5C',
    text: '#FFFFFF',
    'text-muted': '#D0D0D0',
    'text-dim': '#A0A0A0',
    accent: '#FFD400',
    'accent-contrast': '#000000',
    success: '#00FF85',
    warning: '#FFB300',
    danger: '#FF5470',
    rating: '#FFD400',
    'waveform-low': '#3D8BFF',
    'waveform-mid': '#FFB300',
    'waveform-high': '#FFFFFF',
    playhead: '#FFFFFF',
    'format-aiff': '#B388FF',
  },
};

/** Fundo azul-petróleo e acento ciano, no clima de equipamento de DJ. */
export const cabine: Theme = {
  id: 'cabine',
  name: 'tema-cabine',
  base: 'dark',
  radius,
  font,
  colors: {
    bg: '#0A1316',
    'surface-1': '#101C20',
    'surface-2': '#172830',
    'surface-3': '#1F343D',
    border: '#243B45',
    text: '#E6F1F4',
    'text-muted': '#85A2AD',
    'text-dim': '#566F79',
    accent: '#19D3C5',
    'accent-contrast': '#04201D',
    success: '#3DDC84',
    warning: '#FFC043',
    danger: '#FF5470',
    rating: '#FFC043',
    'waveform-low': '#19D3C5',
    'waveform-mid': '#FF9F43',
    'waveform-high': '#F4F4F4',
    playhead: '#FFFFFF',
    'format-aiff': '#9B8CFF',
  },
};

export const builtinThemes: Theme[] = [estudioEscuro, estudioClaro, altoContraste, cabine];
