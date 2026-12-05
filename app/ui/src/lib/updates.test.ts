import { describe, expect, it } from 'vitest';
import { megabytes, percent, wasDismissed } from './updates';

describe('atualizações', () => {
  it('calcula a porcentagem do download', () => {
    expect(percent(50, 200)).toBe(25);
    expect(percent(300, 200)).toBe(100);
    expect(percent(10, null)).toBeNull();
    expect(percent(10, 0)).toBeNull();
  });

  it('formata megabytes em português', () => {
    expect(megabytes(42_300_000)).toBe('42,3 MB');
  });

  it('só dispensa a versão escolhida', () => {
    expect(wasDismissed('0.2.0', '0.2.0')).toBe(true);
    expect(wasDismissed('0.2.0', '0.3.0')).toBe(false);
    expect(wasDismissed(null, '0.2.0')).toBe(false);
  });
});
