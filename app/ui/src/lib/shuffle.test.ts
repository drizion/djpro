import { describe, expect, it } from 'vitest';
import { shuffled } from './shuffle';

describe('shuffled', () => {
  it('mantém os mesmos itens e não altera a lista original', () => {
    const list = [1, 2, 3, 4, 5, 6, 7, 8];
    const out = shuffled(list);
    expect([...out].sort((a, b) => a - b)).toEqual(list);
    expect(list).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
  });

  it('é determinístico com a mesma fonte de números e muda a ordem', () => {
    const seq = (): (() => number) => {
      let n = 0;
      return () => ((n += 0.37) % 1);
    };
    const list = [1, 2, 3, 4, 5, 6];
    expect(shuffled(list, seq())).toEqual(shuffled(list, seq()));
    expect(shuffled(list, seq())).not.toEqual(list);
  });
});
