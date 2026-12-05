/**
 * Famílias de gênero (spec §11.2.4): agrupar estilos ("Funk Bruxaria", "Funk Berimbau") numa
 * família ("Funk"), como mostrar os nomes e o que gravar nas tags. As preferências ficam neste
 * computador; a organização em si está no banco (gênero com `parent`).
 */
import { ipc } from '../ipc';
import { displayName, familyOf, findGenre, genreLabel, suggestFamilies, type FamilySuggestion, type GenreTagMode } from '../genres';
import { genreOp, lib } from './library.svelte';

const SHORT_KEY = 'djpro.genres.short';
const TAG_KEY = 'djpro.genres.tag';
const DISMISSED_KEY = 'djpro.genres.dismissedFamilies';

function loadDismissed(): string[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(DISMISSED_KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

export const fam = $state({
  /** Dentro da família, mostrar só o estilo ("Bruxaria" em vez de "Funk Bruxaria"). */
  short: localStorage.getItem(SHORT_KEY) !== '0',
  /** O que gravar na tag do arquivo para um estilo. */
  tag: (['style', 'family-style', 'family'].includes(localStorage.getItem(TAG_KEY) ?? '') ? localStorage.getItem(TAG_KEY) : 'style') as GenreTagMode,
  dismissed: loadDismissed(),
});

export function setShort(on: boolean): void {
  fam.short = on;
  localStorage.setItem(SHORT_KEY, on ? '1' : '0');
}

export function setTagMode(mode: GenreTagMode): void {
  fam.tag = mode;
  localStorage.setItem(TAG_KEY, mode);
}

const keyOf = (s: FamilySuggestion): string => s.name.toLowerCase();

/** Famílias que a biblioteca sugere agora (as que o DJ dispensou não voltam). */
export const familySuggestions = (): FamilySuggestion[] => suggestFamilies(lib.genres).filter((s) => !fam.dismissed.includes(keyOf(s)));

export function dismissFamily(s: FamilySuggestion): void {
  fam.dismissed = [...fam.dismissed, keyOf(s)];
  localStorage.setItem(DISMISSED_KEY, JSON.stringify(fam.dismissed));
}

/** Há ao menos uma família na biblioteca. */
export const hasFamilies = (): boolean => lib.genres.some((g) => g.parent !== null);

/** O gênero como aparece nas telas: dentro de uma família, só o estilo (se a opção está ligada). */
export function shown(name: string | null | undefined): string {
  const g = findGenre(lib.genres, name);
  return g ? displayName(lib.genres, g, fam.short) : (name ?? '');
}

/** "Funk › Bruxaria" para um estilo; o nome comum para os outros. */
export const labelOf = (name: string | null | undefined): string => genreLabel(lib.genres, name, fam.short);

/** A família do gênero com este nome, se ele é um estilo. */
export const familyNameOf = (name: string | null | undefined): string | undefined => {
  const g = findGenre(lib.genres, name);
  return g ? familyOf(lib.genres, g)?.name : undefined;
};

/** Agrupa os estilos na família (cria, se ainda não existe) e mescla as variações do nome. */
export async function groupFamily(s: FamilySuggestion, styles: number[], duplicates: number[]): Promise<boolean> {
  return genreOp(() => ipc.genreGroup(s.existing ? { id: s.existing.id } : { name: s.name }, styles, duplicates));
}
