import { describe, expect, it } from 'vitest';
import { TOUR_STEPS, TOUR_VERSION, cardPosition, isSeen } from './tour';

const view = { width: 1200, height: 800 };
const card = { width: 340, height: 200 };

describe('passeio', () => {
  it('lembra a versão vista', () => {
    expect(isSeen(TOUR_VERSION)).toBe(true);
    expect(isSeen(null)).toBe(false);
    expect(isSeen('0')).toBe(false);
  });

  it('tem passos com textos e sem repetir id', () => {
    const ids = TOUR_STEPS.map((s) => s.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(TOUR_STEPS[0]?.telemetry).toBe(true);
  });

  it('centraliza sem destaque', () => {
    expect(cardPosition(null, view, card)).toEqual({ left: 430, top: 300 });
  });

  it('põe o cartão embaixo do destaque', () => {
    const p = cardPosition({ left: 100, top: 40, width: 120, height: 30 }, view, card);
    expect(p).toEqual({ left: 100, top: 84 });
  });

  it('põe em cima quando não cabe embaixo e mantém dentro da janela', () => {
    const p = cardPosition({ left: 1150, top: 700, width: 40, height: 30 }, view, card);
    expect(p.top).toBe(700 - 14 - 200);
    expect(p.left).toBe(1200 - 340 - 12);
  });

  it('vai ao lado quando o destaque ocupa a altura', () => {
    const p = cardPosition({ left: 0, top: 0, width: 240, height: 800 }, view, card);
    expect(p.left).toBe(254);
  });
});
