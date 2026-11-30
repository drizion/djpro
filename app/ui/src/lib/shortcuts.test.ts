import { describe, expect, it } from 'vitest';
import { isFirstBeatKey } from './shortcuts';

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
