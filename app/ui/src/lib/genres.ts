/**
 * Famílias e estilos de gênero (spec §11.2.4, subgênero): "Funk" é uma família e "Funk Bruxaria",
 * "Funk Berimbau" são estilos dela. Funções puras sobre a lista de gêneros, para a árvore da
 * biblioteca, o Treinar, o Garimpo e o agrupamento sugerido.
 */
import type { GenreCount } from './ipc';

/** Separadores que podem vir depois do nome da família no nome do estilo. */
const SEPARATORS = /^[\s\-–—:/_·]+/;

/** O nome do estilo sem o da família na frente ("Funk Bruxaria" → "Bruxaria"). */
export function shortStyleName(style: string, family: string): string {
  const s = style.trim();
  const f = family.trim();
  if (!f || s.length <= f.length || s.slice(0, f.length).toLowerCase() !== f.toLowerCase()) return s;
  const rest = s.slice(f.length);
  const trimmed = rest.replace(SEPARATORS, '');
  // Só vale se havia um separador ("Funkeiro" não é "Funk" + "eiro") e se sobrou algo.
  return trimmed && rest !== trimmed ? trimmed : s;
}

const byFavoriteThenUse = (a: GenreCount, b: GenreCount): number =>
  Number(b.favorite) - Number(a.favorite) || b.tracks - a.tracks || a.name.localeCompare(b.name);

/** Os estilos de uma família: favoritos primeiro, depois os mais usados. */
export function stylesOf(genres: GenreCount[], family: number): GenreCount[] {
  return genres.filter((g) => g.parent === family).sort(byFavoriteThenUse);
}

export const isFamily = (genres: GenreCount[], id: number): boolean => genres.some((g) => g.parent === id);

/** Gêneros que não são estilo de outro: famílias e gêneros soltos. */
export const topLevel = (genres: GenreCount[]): GenreCount[] => genres.filter((g) => g.parent === null);

/** A família de um gênero, se ele é um estilo. */
export function familyOf(genres: GenreCount[], g: Pick<GenreCount, 'parent'>): GenreCount | undefined {
  return g.parent === null ? undefined : genres.find((x) => x.id === g.parent);
}

/** Faixas num gênero contando os estilos dele (a lista da família traz os dois). */
export const treeTracks = (genres: GenreCount[], g: GenreCount): number =>
  g.tracks + stylesOf(genres, g.id).reduce((n, s) => n + s.tracks, 0);

/** Acha o gênero por nome, sem diferenciar maiúsculas. */
export const findGenre = (genres: GenreCount[], name: string | null | undefined): GenreCount | undefined =>
  name ? genres.find((g) => g.name.toLowerCase() === name.toLowerCase()) : undefined;

/** Como mostrar o gênero: dentro de uma família, só o estilo (se `short`), senão o nome inteiro. */
export function displayName(genres: GenreCount[], g: GenreCount, short: boolean): string {
  const family = familyOf(genres, g);
  return family && short ? shortStyleName(g.name, family.name) : g.name;
}

/** "Funk › Bruxaria" para um estilo; o nome comum para os outros. */
export function genreLabel(genres: GenreCount[], name: string | null | undefined, short = true): string {
  const g = findGenre(genres, name);
  if (!g) return name ?? '';
  const family = familyOf(genres, g);
  return family ? `${family.name} › ${short ? shortStyleName(g.name, family.name) : g.name}` : g.name;
}

/** Um grupo de gêneros que parece uma família: "Funk Bruxaria", "Funk Berimbau"... */
export type FamilySuggestion = {
  /** Nome da família (como será criada, se ainda não existe). */
  name: string;
  /** Gênero que já é a família (ex.: "Funk"), se existe. */
  existing: GenreCount | null;
  /** Os estilos: gêneros que começam com o nome da família. */
  styles: GenreCount[];
  /** Variações do próprio nome ("funk" e "Funk"): são mescladas na família. */
  duplicates: GenreCount[];
};

const firstWord = (name: string): string => name.trim().split(/[\s\-–—:/_·]+/)[0] ?? '';

/**
 * Famílias que a biblioteca já sugere pelos nomes: duas ou mais gêneros que começam com a mesma
 * palavra e ainda não estão numa família. Os que têm mais faixas vêm primeiro.
 */
export function suggestFamilies(genres: GenreCount[]): FamilySuggestion[] {
  const loose = genres.filter((g) => g.parent === null);
  const groups = new Map<string, GenreCount[]>();
  for (const g of loose) {
    const word = firstWord(g.name).toLowerCase();
    if (word.length >= 3) groups.set(word, [...(groups.get(word) ?? []), g]);
  }
  const out: FamilySuggestion[] = [];
  for (const [word, members] of groups) {
    const same = members.filter((g) => g.name.trim().toLowerCase() === word);
    const styles = members.filter((g) => g.name.trim().toLowerCase() !== word && !isFamily(genres, g.id));
    if (styles.length < 2) continue;
    // A família é o gênero que já tem esse nome; entre variações, a que já tem estilos ou mais faixas.
    const existing = [...same].sort((a, b) => Number(isFamily(genres, b.id)) - Number(isFamily(genres, a.id)) || b.tracks - a.tracks)[0] ?? null;
    out.push({
      name: existing?.name ?? word.charAt(0).toUpperCase() + word.slice(1),
      existing,
      styles: styles.sort(byFavoriteThenUse),
      duplicates: same.filter((g) => g !== existing),
    });
  }
  return out.sort((a, b) => b.styles.reduce((n, g) => n + g.tracks, 0) - a.styles.reduce((n, g) => n + g.tracks, 0));
}

/** O que gravar na tag do arquivo para um estilo (espelha o backend). */
export type GenreTagMode = 'style' | 'family-style' | 'family';

export function tagText(mode: GenreTagMode, genre: string, family: string | undefined): string {
  if (!family || mode === 'style') return genre;
  return mode === 'family' ? family : `${family}; ${shortStyleName(genre, family)}`;
}

/**
 * Os gêneros mais prováveis de uma sugestão, do mais para o menos provável: o palpite (sempre
 * primeiro) e as alternativas (`[[nome, confiança], …]` em JSON) com confiança de pelo menos `min`.
 */
export function genreChoices(guess: string, confidence: number, alternativesJson: string | null, max = 3, min = 0.05): { name: string; confidence: number }[] {
  let alts: [string, number][] = [];
  try {
    alts = alternativesJson ? (JSON.parse(alternativesJson) as [string, number][]) : [];
  } catch {
    alts = [];
  }
  const rest = alts
    .filter(([name, c]) => c >= min && name.toLowerCase() !== guess.toLowerCase())
    .sort((a, b) => b[1] - a[1])
    .slice(0, max - 1)
    .map(([name, c]) => ({ name, confidence: c }));
  return [{ name: guess, confidence }, ...rest];
}

/** Gênero sem nenhuma música (nem nos estilos dele) e que não é favorito: some das listas por padrão. */
export const isUnused = (genres: GenreCount[], g: GenreCount): boolean => !g.favorite && treeTracks(genres, g) === 0;

/**
 * Os gêneros que "Apagar gêneros sem música" exclui: sem música e sem estrela. Uma família só entra
 * se todos os estilos dela também entram (um favorito dentro dela a mantém).
 */
export function deletableEmpty(genres: GenreCount[]): GenreCount[] {
  const gone = new Set<number>();
  for (let changed = true; changed; ) {
    changed = false;
    for (const g of genres) {
      if (gone.has(g.id) || g.favorite || g.tracks > 0) continue;
      if (genres.every((c) => c.parent !== g.id || gone.has(c.id))) {
        gone.add(g.id);
        changed = true;
      }
    }
  }
  return genres.filter((g) => gone.has(g.id));
}
