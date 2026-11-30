/** Beatgrid: linhas de tempo/compasso a partir do BPM e do primeiro tempo (spec §10.7). */

export type Beat = { ms: number; /** Posição no compasso, 0 = primeiro tempo. */ index: number };

export const BEATS_PER_BAR = 4;

/** Duração de um tempo em ms. */
export const beatMs = (bpm: number): number => 60_000 / bpm;

/** Tempos dentro de [from, to] ms. O primeiro tempo do grid é o tempo 1 de um compasso. */
export function beatsBetween(firstMs: number, bpm: number, from: number, to: number): Beat[] {
  if (!(bpm > 0) || to < from) return [];
  const step = beatMs(bpm);
  const start = Math.ceil((from - firstMs) / step);
  const out: Beat[] = [];
  for (let n = start; firstMs + n * step <= to; n++) {
    out.push({ ms: firstMs + n * step, index: ((n % BEATS_PER_BAR) + BEATS_PER_BAR) % BEATS_PER_BAR });
  }
  return out;
}

/** Tempo mais próximo de `ms` (nunca antes do início da faixa). */
export function snapToBeat(ms: number, firstMs: number, bpm: number): number {
  if (!(bpm > 0)) return ms;
  const step = beatMs(bpm);
  const n = Math.round((ms - firstMs) / step);
  return Math.max(0, firstMs + n * step);
}
