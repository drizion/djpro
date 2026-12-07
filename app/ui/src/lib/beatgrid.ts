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

/**
 * Batida do grid mais próxima de `ms`, mantendo a fase (nunca antes do início da faixa: se a mais
 * próxima cai antes de 0, vale a primeira depois dele). Sem BPM, não há grid: `null`.
 */
export function nearestBeat(ms: number, firstMs: number, bpm: number): number | null {
  if (!(bpm > 0)) return null;
  const step = beatMs(bpm);
  let at = firstMs + Math.round((ms - firstMs) / step) * step;
  if (at < 0) at += Math.ceil(-at / step) * step;
  return at;
}

/** Como marcar o tempo 1 (spec §10.7): onde fica o novo primeiro tempo e se o grid se mantém. */
export type FirstBeatPlan = { firstMs: number; keepsGrid: boolean };

/**
 * "1º tempo aqui". A grade se mantém (só muda qual batida abre o compasso) quando há grid e o
 * usuário pediu isso: com **Quantizar** ligado e a música tocando — onde o clique cai perto da
 * batida, não nela —, ou com `Shift+'`, que é o pedido explícito quando está parado. Nos outros
 * casos o playhead vira o tempo 1 exato e a grade se desloca até ele.
 */
export function planFirstBeat(args: {
  positionMs: number;
  firstMs: number;
  bpm: number | null;
  quantize: boolean;
  playing: boolean;
  keepGrid: boolean;
}): FirstBeatPlan {
  const { positionMs, firstMs, bpm, quantize, playing, keepGrid } = args;
  const near = bpm && (keepGrid || (quantize && playing)) ? nearestBeat(positionMs, firstMs, bpm) : null;
  return near === null ? { firstMs: Math.round(positionMs), keepsGrid: false } : { firstMs: near, keepsGrid: true };
}

// ---- Loops (spec §10.7.2): duração em tempos, de 1/4 a 64 ----

export const LOOP_BEATS = [0.25, 0.5, 1, 2, 4, 8, 16, 32, 64] as const;
export const DEFAULT_LOOP_BEATS = 4;

/** Duração do loop em ms. */
export const loopMs = (beats: number, bpm: number): number => beats * beatMs(bpm);

/** Próximo tamanho de loop: metade (`-1`) ou o dobro (`+1`), dentro de 1/4 a 64. */
export function stepLoop(beats: number, dir: -1 | 1): number {
  const next = dir > 0 ? beats * 2 : beats / 2;
  return Math.min(64, Math.max(0.25, next));
}

/** Duração em tempos para mostrar: "1/4", "1/2", "4"; sem BPM (ou fora do grid), `null`. */
export function beatsLabel(lengthMs: number, bpm: number | null): string | null {
  if (!bpm || !(bpm > 0)) return null;
  const beats = lengthMs / beatMs(bpm);
  const near = LOOP_BEATS.find((b) => Math.abs(b - beats) / b < 0.02);
  if (near === undefined) return null;
  return near === 0.25 ? '1/4' : near === 0.5 ? '1/2' : String(near);
}

/**
 * Teclado `L` + duração: os dígitos digitados depois do `L`. Devolve o tamanho quando já dá para
 * decidir (`done`): "8" fecha na hora, "1" ainda pode virar "16", "3" só vale como "32".
 */
export function loopDigits(buffer: string): { beats: number | null; done: boolean } {
  const whole = LOOP_BEATS.filter((b) => b >= 1).map(String);
  const exact = whole.includes(buffer) ? Number(buffer) : null;
  const longer = whole.some((w) => w.length > buffer.length && w.startsWith(buffer));
  if (!longer) return { beats: exact, done: true };
  return { beats: exact, done: false };
}

/**
 * Loop ativo durante a reprodução: ao cruzar o fim, volta ao início (mantém o que passou do fim,
 * para o tempo não "escorregar"). Fora do loop (o usuário pulou), não mexe.
 */
export function wrapLoop(prev: number, now: number, start: number, length: number): number | null {
  const end = start + length;
  if (length <= 0 || prev >= end || now < end || prev < start - 50) return null;
  return start + ((now - end) % length);
}
