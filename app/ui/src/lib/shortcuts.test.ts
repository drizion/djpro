import { describe, expect, it } from 'vitest';
import { isFirstBeatKeepGridKey, isFirstBeatKey } from './shortcuts';

const key = (o: Partial<KeyboardEvent>): Pick<KeyboardEvent, 'code' | 'key' | 'shiftKey' | 'altKey' | 'ctrlKey' | 'metaKey'> => ({
  code: '',
  key: '',
  shiftKey: false,
  altKey: false,
  ctrlKey: false,
  metaKey: false,
  ...o,
});

describe('isFirstBeatKey', () => {
  it('reconhece a tecla à esquerda do 1 (ABNT2 e outros)', () => {
    expect(isFirstBeatKey(key({ code: 'Backquote', key: "'" }))).toBe(true);
    expect(isFirstBeatKey(key({ code: 'Backquote', key: '`' }))).toBe(true);
    expect(isFirstBeatKey(key({ key: "'" }))).toBe(true);
  });

  it('ignora com modificadores e outras teclas', () => {
    expect(isFirstBeatKey(key({ code: 'Backquote', key: '"', shiftKey: true }))).toBe(false);
    expect(isFirstBeatKey(key({ code: 'Backquote', ctrlKey: true }))).toBe(false);
    expect(isFirstBeatKey(key({ code: 'Digit1', key: '1' }))).toBe(false);
  });
});

describe('isFirstBeatKeepGridKey', () => {
  it('é o mesmo botão com Shift (sai como " no ABNT2)', () => {
    expect(isFirstBeatKeepGridKey(key({ code: 'Backquote', key: '"', shiftKey: true }))).toBe(true);
    expect(isFirstBeatKeepGridKey(key({ code: 'Quote', key: '"', shiftKey: true }))).toBe(true);
  });

  it('sem Shift ou com outros modificadores não vale', () => {
    expect(isFirstBeatKeepGridKey(key({ code: 'Backquote', key: "'" }))).toBe(false);
    expect(isFirstBeatKeepGridKey(key({ code: 'Backquote', shiftKey: true, ctrlKey: true }))).toBe(false);
    expect(isFirstBeatKeepGridKey(key({ code: 'Digit1', key: '!', shiftKey: true }))).toBe(false);
  });
});
