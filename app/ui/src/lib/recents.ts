/** Áreas de trabalho abertas por último (tela inicial). Lógica pura; o armazenamento é injetado. */
export type Recent = { path: string; name: string; openedAt: number };

export const MAX_RECENTS = 8;

/** Nome mostrado: o do arquivo, sem a extensão. */
export function nameOf(path: string): string {
  return path.split(/[\\/]/).pop()?.replace(/\.djpro$/i, '') || path;
}

const same = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

/** Põe `path` no topo (sem repetir, ignorando maiúsculas), limitando o tamanho da lista. */
export function withRecent(list: readonly Recent[], path: string, now: number): Recent[] {
  return [{ path, name: nameOf(path), openedAt: now }, ...list.filter((r) => !same(r.path, path))].slice(0, MAX_RECENTS);
}

export function withoutRecent(list: readonly Recent[], path: string): Recent[] {
  return list.filter((r) => !same(r.path, path));
}

/** Lê a lista gravada; qualquer coisa fora do formato vira lista vazia. */
export function parseRecents(text: string | null): Recent[] {
  try {
    const v: unknown = JSON.parse(text ?? '[]');
    if (!Array.isArray(v)) return [];
    return v
      .filter((r): r is Recent => typeof r?.path === 'string' && typeof r?.name === 'string' && typeof r?.openedAt === 'number')
      .slice(0, MAX_RECENTS);
  } catch {
    return [];
  }
}
