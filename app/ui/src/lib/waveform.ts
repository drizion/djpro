/** Waveform de três bandas (formato `DJW1` de `djpro-audio::waveform`) e utilitários de desenho. */

export type Waveform = {
  binsPerSec: number;
  durationMs: number;
  /** 3 bytes por bin: grave, médio, agudo (0–255). */
  bins: Uint8Array;
  count: number;
};

const HEADER = 16;

/** Lê os bytes devolvidos pelo comando `track_waveform`. */
export function parseWaveform(buf: ArrayBuffer): Waveform {
  const view = new DataView(buf);
  const magic = String.fromCharCode(...new Uint8Array(buf, 0, Math.min(4, buf.byteLength)));
  if (magic !== 'DJW1' || buf.byteLength < HEADER) throw new Error('waveform inválida');
  const count = view.getUint32(12, true);
  if (buf.byteLength < HEADER + count * 3) throw new Error('waveform truncada');
  return {
    binsPerSec: view.getUint32(4, true),
    durationMs: view.getUint32(8, true),
    bins: new Uint8Array(buf, HEADER, count * 3),
    count,
  };
}

/** Maior valor de cada banda entre os bins `[from, to)` (cobre ao menos um bin). */
export function peak(w: Waveform, from: number, to: number): [number, number, number] {
  const a = Math.max(0, Math.floor(from));
  const b = Math.min(w.count, Math.max(a + 1, Math.ceil(to)));
  let l = 0;
  let m = 0;
  let h = 0;
  for (let i = a; i < b; i++) {
    const o = i * 3;
    l = Math.max(l, w.bins[o] ?? 0);
    m = Math.max(m, w.bins[o + 1] ?? 0);
    h = Math.max(h, w.bins[o + 2] ?? 0);
  }
  return [l, m, h];
}

export type Rgb = [number, number, number];

/** `#RGB` ou `#RRGGBB` → componentes. Cor inválida vira cinza. */
export function parseColor(css: string): Rgb {
  const s = css.trim().replace('#', '');
  const full = s.length === 3 ? [...s].map((c) => c + c).join('') : s;
  if (!/^[0-9a-f]{6}$/i.test(full)) return [128, 128, 128];
  return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16)) as Rgb;
}

/** Mistura as cores das bandas na proporção em que cada uma aparece neste trecho. */
export function mixBands(bands: [number, number, number], colors: [Rgb, Rgb, Rgb]): Rgb {
  const total = bands[0] + bands[1] + bands[2];
  if (total === 0) return colors[1];
  const out: Rgb = [0, 0, 0];
  for (let b = 0; b < 3; b++) {
    for (let c = 0; c < 3; c++) out[c] = (out[c] ?? 0) + ((colors[b]?.[c] ?? 0) * (bands[b] ?? 0)) / total;
  }
  return out.map(Math.round) as Rgb;
}

/** `m:ss.mmm` para o contador do painel. */
export function formatTime(ms: number): string {
  const t = Math.max(0, Math.round(ms));
  const m = Math.floor(t / 60000);
  const s = Math.floor((t % 60000) / 1000);
  return `${m}:${String(s).padStart(2, '0')}.${String(t % 1000).padStart(3, '0')}`;
}
