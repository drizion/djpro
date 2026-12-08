// Filtros estruturados da barra da Biblioteca (painel "Filtros"). Funções puras, sem tela.
import type { TrackQuery } from './ipc';

/** Os campos do filtro de `TrackQuery` que o painel controla. */
export type FilterFields = Pick<TrackQuery, 'bpm_ranges' | 'keys' | 'energy' | 'ratings' | 'genres'>;

export const BPM_LIMITS = { min: 40, max: 250 } as const;
/** Atalhos de BPM do painel: [mín, máx], `null` = sem limite daquele lado. */
export const BPM_PRESETS: [number | null, number | null][] = [
  [null, 100],
  [100, 124],
  [124, 130],
  [130, null],
];

/** Lê "124" ou "124,5" ou "124.5"; vazio ou inválido vira `null`. */
export function parseNum(text: string): number | null {
  const n = Number(text.trim().replace(',', '.'));
  return text.trim() !== '' && Number.isFinite(n) && n >= 0 ? n : null;
}

/** Faixa de BPM com extremos abertos viram os limites do app; sem nenhum extremo, sem filtro. */
export function bpmRangeOf(min: number | null, max: number | null): [number, number][] {
  if (min == null && max == null) return [];
  return [[min ?? 0, max ?? 999]];
}

/** Extremos de uma faixa única (para preencher os campos); `null` = zero ou várias faixas. */
export function bpmBounds(ranges: [number, number][] | undefined): { min: number | null; max: number | null } | null {
  if (ranges?.length !== 1) return null;
  const [a, b] = ranges[0] as [number, number];
  const lo = Math.min(a, b);
  const hi = Math.max(a, b);
  return { min: lo <= 0 ? null : lo, max: hi >= 999 ? null : hi };
}

/** Notas de `n` a 5 (a "nota mínima"); 0 = sem filtro. */
export function ratingsFrom(min: number): number[] {
  return min <= 0 ? [] : Array.from({ length: 6 - Math.min(min, 5) }, (_, i) => Math.min(min, 5) + i);
}

/** A nota mínima que gera estas notas; `null` se a seleção não for "de n a 5". */
export function minRating(ratings: number[] | undefined): number | null {
  if (!ratings?.length) return 0;
  const sorted = [...ratings].sort((a, b) => a - b);
  const first = sorted[0] as number;
  const ok = first > 0 && sorted.every((r, i) => r === first + i) && sorted[sorted.length - 1] === 5;
  return ok ? first : null;
}

/** Quantos grupos de filtro estão ligados (o selo do botão Filtros). */
export function activeCount(q: Partial<FilterFields>): number {
  return [q.bpm_ranges?.length, q.keys?.length, q.energy, q.ratings?.length, q.genres?.length].filter(Boolean).length;
}

/** Tons no círculo de Camelot, na ordem de mixagem: 1A, 1B, 2A… */
export const CAMELOT_KEYS: string[] = Array.from({ length: 12 }, (_, i) => [`${i + 1}A`, `${i + 1}B`]).flat();
