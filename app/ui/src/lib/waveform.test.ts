import { describe, expect, it } from 'vitest';
import { formatTime, mixBands, parseColor, parseWaveform, peak } from './waveform';

function encode(bins: number[][], bps = 200, durationMs = 1000): ArrayBuffer {
  const buf = new ArrayBuffer(16 + bins.length * 3);
  new Uint8Array(buf, 0, 4).set([...'DJW1'].map((c) => c.charCodeAt(0)));
  const v = new DataView(buf);
  v.setUint32(4, bps, true);
  v.setUint32(8, durationMs, true);
  v.setUint32(12, bins.length, true);
  new Uint8Array(buf, 16).set(bins.flat());
  return buf;
}

describe('parseWaveform', () => {
  it('lê o cabeçalho e os bins no formato do Rust', () => {
    const w = parseWaveform(encode([[1, 2, 3], [4, 5, 6]], 200, 2500));
    expect(w).toMatchObject({ binsPerSec: 200, durationMs: 2500, count: 2 });
    expect([...w.bins]).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it('rejeita lixo e dados truncados', () => {
    expect(() => parseWaveform(new ArrayBuffer(4))).toThrow();
    expect(() => parseWaveform(encode([[1, 2, 3]]).slice(0, 17))).toThrow();
  });
});

describe('peak', () => {
  const w = parseWaveform(encode([[1, 9, 0], [5, 2, 7], [3, 3, 3]]));
  it('pega o maior de cada banda no intervalo', () => {
    expect(peak(w, 0, 2)).toEqual([5, 9, 7]);
    expect(peak(w, 2, 3)).toEqual([3, 3, 3]);
  });
  it('sempre cobre ao menos um bin e respeita os limites', () => {
    expect(peak(w, 1, 1)).toEqual([5, 2, 7]);
    expect(peak(w, -5, 100)).toEqual([5, 9, 7]);
    expect(peak(w, 10, 12)).toEqual([0, 0, 0]);
  });
});

describe('cores', () => {
  it('lê hex curto e longo', () => {
    expect(parseColor('#2E7CF6')).toEqual([46, 124, 246]);
    expect(parseColor('#fff')).toEqual([255, 255, 255]);
    expect(parseColor('lixo')).toEqual([128, 128, 128]);
  });
  it('mistura na proporção das bandas', () => {
    const c: [[number, number, number], [number, number, number], [number, number, number]] = [
      [255, 0, 0],
      [0, 255, 0],
      [0, 0, 255],
    ];
    expect(mixBands([10, 0, 0], c)).toEqual([255, 0, 0]);
    expect(mixBands([5, 5, 0], c)).toEqual([128, 128, 0]);
  });
});

describe('formatTime', () => {
  it('formata minutos, segundos e milissegundos', () => {
    expect(formatTime(134_380)).toBe('2:14.380');
    expect(formatTime(-5)).toBe('0:00.000');
  });
});
