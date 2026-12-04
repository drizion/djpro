import { describe, expect, it } from 'vitest';
import { beatsBetween, beatsLabel, loopDigits, loopMs, snapToBeat, stepLoop, wrapLoop } from './beatgrid';

describe('beatgrid', () => {
  it('gera os tempos a partir do primeiro tempo, marcando o início do compasso', () => {
    const b = beatsBetween(100, 120, 0, 2100); // 500 ms por tempo
    expect(b.map((x) => x.ms)).toEqual([100, 600, 1100, 1600, 2100]);
    expect(b.map((x) => x.index)).toEqual([0, 1, 2, 3, 0]);
  });

  it('antes do primeiro tempo o compasso continua para trás', () => {
    const b = beatsBetween(1000, 120, 0, 1000);
    expect(b.map((x) => x.ms)).toEqual([0, 500, 1000]);
    expect(b.map((x) => x.index)).toEqual([2, 3, 0]);
  });

  it('sem BPM não há grid', () => {
    expect(beatsBetween(0, 0, 0, 1000)).toEqual([]);
  });

  it('o cue gruda no tempo mais próximo', () => {
    expect(snapToBeat(640, 100, 120)).toBe(600);
    expect(snapToBeat(870, 100, 120)).toBe(1100);
    expect(snapToBeat(10, 400, 120)).toBe(0);
  });

  it('loop: duração em ms, metade e dobro dentro de 1/4 a 64', () => {
    expect(loopMs(4, 120)).toBe(2000);
    expect(stepLoop(4, 1)).toBe(8);
    expect(stepLoop(0.25, -1)).toBe(0.25);
    expect(stepLoop(64, 1)).toBe(64);
  });

  it('loop: mostra a duração em tempos quando cabe no grid', () => {
    expect(beatsLabel(2000, 120)).toBe('4');
    expect(beatsLabel(125, 120)).toBe('1/4');
    expect(beatsLabel(1875, 128)).toBe('4');
    expect(beatsLabel(1300, 120)).toBeNull();
    expect(beatsLabel(2000, null)).toBeNull();
  });

  it('loop: L + dígitos decide o tamanho assim que não há como continuar', () => {
    expect(loopDigits('8')).toEqual({ beats: 8, done: true });
    expect(loopDigits('1')).toEqual({ beats: 1, done: false });
    expect(loopDigits('16')).toEqual({ beats: 16, done: true });
    expect(loopDigits('3')).toEqual({ beats: null, done: false });
    expect(loopDigits('32')).toEqual({ beats: 32, done: true });
    expect(loopDigits('5')).toEqual({ beats: null, done: true });
  });

  it('loop ativo: volta ao início ao cruzar o fim e ignora saltos de fora', () => {
    expect(wrapLoop(1990, 2010, 0, 2000)).toBe(10);
    expect(wrapLoop(1000, 1500, 0, 2000)).toBeNull();
    expect(wrapLoop(5000, 5100, 0, 2000)).toBeNull();
  });
});
