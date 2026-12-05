import { describe, expect, it } from 'vitest';
import type { GenreCount } from './ipc';
import { deletableEmpty, displayName, genreChoices, isUnused, familyOf, genreLabel, shortStyleName, stylesOf, suggestFamilies, tagText, treeTracks } from './genres';

let next = 1;
const g = (name: string, tracks = 0, extra: Partial<GenreCount> = {}): GenreCount => ({
  id: next++,
  name,
  parent: null,
  color: '#fff',
  favorite: false,
  sort_order: 0,
  tracks,
  aliases: [],
  ...extra,
});

describe('shortStyleName', () => {
  it('tira o nome da família só quando há separador e sobra algo', () => {
    expect(shortStyleName('Funk Bruxaria', 'Funk')).toBe('Bruxaria');
    expect(shortStyleName('FUNK - Berimbau', 'Funk')).toBe('Berimbau');
    expect(shortStyleName('Funk', 'Funk')).toBe('Funk');
    expect(shortStyleName('Funkeiro', 'Funk')).toBe('Funkeiro');
    expect(shortStyleName('Favela Bass', 'Funk')).toBe('Favela Bass');
  });
});

describe('árvore de gêneros', () => {
  const funk = g('Funk', 5);
  const brux = g('Funk Bruxaria', 20, { parent: funk.id });
  const berim = g('Funk Berimbau', 30, { parent: funk.id, favorite: true });
  const house = g('House', 9);
  const all = [funk, brux, berim, house];

  it('lista os estilos com favoritos e mais usados primeiro', () => {
    expect(stylesOf(all, funk.id).map((x) => x.name)).toEqual(['Funk Berimbau', 'Funk Bruxaria']);
    expect(familyOf(all, brux)?.name).toBe('Funk');
    expect(familyOf(all, house)).toBeUndefined();
  });

  it('soma as faixas da família com as dos estilos', () => {
    expect(treeTracks(all, funk)).toBe(55);
    expect(treeTracks(all, house)).toBe(9);
  });

  it('mostra só o estilo dentro da família, ou o nome inteiro', () => {
    expect(displayName(all, brux, true)).toBe('Bruxaria');
    expect(displayName(all, brux, false)).toBe('Funk Bruxaria');
    expect(displayName(all, house, true)).toBe('House');
    expect(genreLabel(all, 'funk bruxaria')).toBe('Funk › Bruxaria');
    expect(genreLabel(all, 'House')).toBe('House');
    expect(genreLabel(all, 'Inexistente')).toBe('Inexistente');
  });
});

describe('suggestFamilies', () => {
  it('agrupa os gêneros que começam com a mesma palavra e mescla as variações do nome', () => {
    const list = [g('Funk', 3), g('funk', 1), g('Funk Bruxaria', 20), g('Funk Berimbau', 30), g('FUNK RJ', 2), g('House', 9), g('House Latina', 4)];
    const [s, ...rest] = suggestFamilies(list);
    expect(s?.name).toBe('Funk');
    expect(s?.existing?.name).toBe('Funk');
    expect(s?.styles.map((x) => x.name)).toEqual(['Funk Berimbau', 'Funk Bruxaria', 'FUNK RJ']);
    expect(s?.duplicates.map((x) => x.name)).toEqual(['funk']);
    // "House" tem só um estilo: não vira sugestão.
    expect(rest).toEqual([]);
  });

  it('cria a família quando só existem os estilos, e ignora quem já está numa família', () => {
    const a = g('Techno Peak', 5);
    const b = g('Techno Melodic', 2);
    const sug = suggestFamilies([a, b, g('Techno Raw', 1, { parent: 99 })]);
    expect(sug).toHaveLength(1);
    expect(sug[0]?.existing).toBeNull();
    expect(sug[0]?.name).toBe('Techno');
    expect(sug[0]?.styles).toHaveLength(2);
  });
});

describe('tagText', () => {
  it('formata a tag de um estilo, sem mexer em quem não tem família', () => {
    expect(tagText('style', 'Funk Bruxaria', 'Funk')).toBe('Funk Bruxaria');
    expect(tagText('family-style', 'Funk Bruxaria', 'Funk')).toBe('Funk; Bruxaria');
    expect(tagText('family', 'Funk Bruxaria', 'Funk')).toBe('Funk');
    expect(tagText('family', 'House', undefined)).toBe('House');
  });
});

describe('genreChoices', () => {
  it('mostra o palpite e os 2 mais prováveis em seguida, do maior para o menor', () => {
    const c = genreChoices('Funk Berimbau', 0.64, JSON.stringify([['Funk Techno', 0.06], ['Funk Rítmado', 0.22], ['House', 0.09]]));
    expect(c.map((x) => x.name)).toEqual(['Funk Berimbau', 'Funk Rítmado', 'House']);
  });

  it('ignora o que quase não tem chance e repetições do palpite', () => {
    const c = genreChoices('House', 0.8, JSON.stringify([['house', 0.5], ['Techno', 0.02]]));
    expect(c.map((x) => x.name)).toEqual(['House']);
  });
});

describe('gêneros sem música', () => {
  it('some por padrão, menos o favorito, e a família com música nos estilos fica', () => {
    const fam = g('Funk', 0);
    const usado = g('Funk Bruxaria', 4, { parent: fam.id });
    const vazio = g('Funk Antigo', 0, { parent: fam.id });
    const fav = g('Favorito vazio', 0, { favorite: true });
    const solto = g('Solto', 0);
    const all = [fam, usado, vazio, fav, solto];
    expect(all.filter((x) => isUnused(all, x)).map((x) => x.name)).toEqual(['Funk Antigo', 'Solto']);
  });

  it('apagar leva os vazios sem estrela e a família só quando todos os estilos saem', () => {
    const fam = g('Vazia', 0);
    const a = g('A', 0, { parent: fam.id });
    const b = g('B', 0, { parent: fam.id });
    const famFav = g('Com favorito', 0);
    const c = g('C', 0, { parent: famFav.id });
    const d = g('D', 0, { parent: famFav.id, favorite: true });
    const usada = g('Usada', 3);
    const all = [fam, a, b, famFav, c, d, usada];
    expect(deletableEmpty(all).map((x) => x.name)).toEqual(['Vazia', 'A', 'B', 'C']);
  });
});
