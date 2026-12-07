import { describe, expect, it } from 'vitest';
import { beatsBetween, beatsLabel, loopDigits, loopMs, nearestBeat, planFirstBeat, snapToBeat, stepLoop, wrapLoop } from './beatgrid';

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

describe('tempo 1 quantizado', () => {
  // 120 BPM = 500 ms por tempo; grid detectado em 100 ms.
  it('acha a batida do grid mais próxima, antes ou depois do ponto', () => {
    expect(nearestBeat(640, 100, 120)).toBe(600);
    expect(nearestBeat(870, 100, 120)).toBe(1100);
    expect(nearestBeat(1100, 100, 120)).toBe(1100);
    expect(nearestBeat(5, 100, 120)).toBe(100);
  });

  it('nunca devolve uma batida antes do início da faixa', () => {
    expect(nearestBeat(0, 400, 120)).toBe(400); // a mais próxima seria -100
    expect(nearestBeat(0, 600, 120)).toBe(100); // 600 - 500 = 100, depois do início
    expect(nearestBeat(10, 740, 120)).toBe(240);
  });

  it('sem BPM não há batida para escolher', () => {
    expect(nearestBeat(500, 0, 0)).toBeNull();
    expect(nearestBeat(500, 0, -1)).toBeNull();
  });

  const base = { positionMs: 1740, firstMs: 100, bpm: 120 as number | null, quantize: true, playing: true, keepGrid: false };

  it('quantizar + tocando: o tempo 1 vai para a batida mais próxima e a fase não muda', () => {
    const p = planFirstBeat(base);
    expect(p).toEqual({ firstMs: 1600, keepsGrid: true });
    // a nova batida 1 está no grid antigo: mesma fase, só trocou quem abre o compasso
    expect((p.firstMs - 100) % 500).toBe(0);
  });

  it('não mexe nas batidas: depois de marcar, os tempos caem nos mesmos ms de antes', () => {
    const before = beatsBetween(100, 120, 0, 4000).map((b) => b.ms);
    const { firstMs } = planFirstBeat({ ...base, positionMs: 2480 });
    const after = beatsBetween(firstMs, 120, 0, 4000);
    expect(after.map((b) => b.ms)).toEqual(before);
    expect(after.find((b) => b.ms === 2600)?.index).toBe(0);
    // o que era o tempo 1 (100 ms) agora cai em outra posição do compasso
    expect(beatsBetween(100, 120, 0, 100)[0]?.index).toBe(0);
    expect(after.find((b) => b.ms === 100)?.index).not.toBe(0);
  });

  it('parado, sem Shift, o playhead vira o tempo 1 exato e a grade vai junto', () => {
    expect(planFirstBeat({ ...base, playing: false })).toEqual({ firstMs: 1740, keepsGrid: false });
  });

  it('parado, com a tecla Shift (manter grade), preserva a grade', () => {
    expect(planFirstBeat({ ...base, playing: false, keepGrid: true })).toEqual({ firstMs: 1600, keepsGrid: true });
  });

  it('tocando com Quantizar desligado, desloca a grade (comportamento de sempre)', () => {
    expect(planFirstBeat({ ...base, quantize: false })).toEqual({ firstMs: 1740, keepsGrid: false });
  });

  it('Shift mantém a grade mesmo com Quantizar desligado', () => {
    expect(planFirstBeat({ ...base, quantize: false, keepGrid: true }).keepsGrid).toBe(true);
  });

  it('sem BPM não há grade para manter: marca o ponto', () => {
    expect(planFirstBeat({ ...base, bpm: null, keepGrid: true })).toEqual({ firstMs: 1740, keepsGrid: false });
  });

  it('o tempo 1 repetido na mesma batida dá o mesmo resultado (sem deriva)', () => {
    let first = 100.3;
    for (let i = 0; i < 50; i++) first = planFirstBeat({ ...base, firstMs: first, positionMs: first + 3 * 500.0 + 40 }).firstMs;
    expect(first).toBeCloseTo(100.3 + 50 * 3 * 500, 6);
  });
});
