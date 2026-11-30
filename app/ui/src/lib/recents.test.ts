import { describe, expect, it } from 'vitest';
import { MAX_RECENTS, nameOf, parseRecents, withRecent, withoutRecent } from './recents';

describe('recentes', () => {
  it('põe o último aberto no topo, sem repetir', () => {
    let list = withRecent([], 'D:/DJ/a.djpro', 1);
    list = withRecent(list, 'D:/DJ/b.djpro', 2);
    list = withRecent(list, 'd:/dj/A.djpro', 3);
    expect(list.map((r) => r.name)).toEqual(['A', 'b']);
    expect(list[0]?.openedAt).toBe(3);
  });

  it('limita o tamanho e remove um item', () => {
    let list = withRecent([], 'x0.djpro', 0);
    for (let i = 1; i < MAX_RECENTS + 3; i++) list = withRecent(list, `x${i}.djpro`, i);
    expect(list).toHaveLength(MAX_RECENTS);
    expect(withoutRecent(list, list[0]?.path ?? '')).toHaveLength(MAX_RECENTS - 1);
  });

  it('nome sem a extensão, com barras dos dois tipos', () => {
    expect(nameOf('E:\\Pendrive\\Sets 2026.djpro')).toBe('Sets 2026');
    expect(nameOf('/home/dj/Sets.DJPRO')).toBe('Sets');
  });

  it('texto estragado vira lista vazia', () => {
    expect(parseRecents(null)).toEqual([]);
    expect(parseRecents('{oops')).toEqual([]);
    expect(parseRecents('{"a":1}')).toEqual([]);
    expect(parseRecents('[{"path":1}]')).toEqual([]);
  });
});
