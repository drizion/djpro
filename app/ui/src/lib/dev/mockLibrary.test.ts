import { describe, expect, it } from 'vitest';
import { mockLibrary } from './mockLibrary';
import type { TrackQuery } from '../ipc';
import { stylesOf, suggestFamilies } from '../genres';

const query = (view: TrackQuery['view']): TrackQuery => ({
  view,
  genre: null,
  folder: null,
  search: '',
  sort: 'artist',
  descending: false,
  offset: 0,
  limit: 50,
});

/** Primeira faixa com gênero que ainda não foi confirmado pelo DJ. */
const unconfirmed = () => {
  const page = mockLibrary.query(query('genre-unconfirmed'));
  expect(page.rows.length).toBeGreaterThan(0);
  return page.rows[0]!;
};

describe('estado do gênero (spec §11.2)', () => {
  it('"Está certo" confirma o gênero e o desfazer volta ao estado anterior', () => {
    const row = unconfirmed();
    const before = mockLibrary.genreUnconfirmedCount();
    const res = mockLibrary.setGenreState([row.id], 'confirmed');
    expect(res.action?.description_key).toBe('history-genre-confirm');
    expect(res.rows[0]?.genre_state).toBe('confirmed');
    expect(mockLibrary.genreUnconfirmedCount()).toBe(before - 1);

    const undone = mockLibrary.undo();
    expect(undone.rows[0]?.genre_state).toBe(row.genre_state);
    expect(mockLibrary.genreUnconfirmedCount()).toBe(before);
  });

  it('marcar como errado deixa o gênero duvidoso, ainda fora do treino', () => {
    const row = unconfirmed();
    const res = mockLibrary.setGenreState([row.id], 'doubtful');
    expect(res.rows[0]?.genre_state).toBe('doubtful');
    expect(res.rows[0]?.genre).toBe(row.genre);
    mockLibrary.undo();
  });

  it('o DJ que escolhe o gênero confirma; a sugestão aceita em lote fica sem revisão', () => {
    const [a, b] = mockLibrary.query(query('no-genre')).rows;
    const picked = mockLibrary.update([a!.id], [{ field: 'genre', value: 'Funk' }]);
    expect(picked.rows[0]?.genre_state).toBe('confirmed');

    mockLibrary.suggestGenres();
    const [sug] = mockLibrary.suggestions('genre').filter((s) => s.track_id === b!.id);
    const batch = mockLibrary.acceptSuggestions([sug!.id], null, false);
    expect(batch.rows[0]?.genre_state).toBe('unreviewed');
  });

  it('a sugestão aceita olhando a faixa já nasce confirmada', () => {
    mockLibrary.suggestGenres();
    const sug = mockLibrary.suggestions('genre')[0]!;
    const res = mockLibrary.acceptSuggestions([sug.id], null, true);
    expect(res.rows[0]?.genre_state).toBe('confirmed');
  });
});

describe('treino e revisão do gênero (spec §11.2.3 e §11.2.4)', () => {
  it('sem treino não há palpite; depois de treinar, a revisão aponta divergências', () => {
    mockLibrary.modelRefresh();
    const status = mockLibrary.modelStatus();
    expect(status.ready).toBe(true);
    const review = mockLibrary.review();
    expect(review.model_ready).toBe(true);
    expect(review.groups.length).toBeGreaterThan(0);
    expect(review.divergent).toBeGreaterThan(0);
  });

  it('a revisão lista os gêneros favoritos primeiro', () => {
    mockLibrary.modelRefresh();
    const groups = mockLibrary.review().groups;
    const firstOther = groups.findIndex((g) => !g.favorite);
    expect(groups.some((g) => g.favorite)).toBe(true);
    expect(firstOther).toBeGreaterThan(0);
    expect(groups.slice(firstOther).every((g) => !g.favorite)).toBe(true);
  });

  it('cada grupo da revisão traz o acerto do gênero, quando há confirmadas para medir', () => {
    mockLibrary.modelRefresh();
    const groups = mockLibrary.review().groups;
    const measured = groups.filter((g) => g.accuracy != null);
    expect(measured.length).toBeGreaterThan(0);
    for (const g of measured) {
      expect(g.accuracy!).toBeGreaterThan(0);
      expect(g.accuracy!).toBeLessThanOrEqual(1);
      expect(g.checked).toBeGreaterThanOrEqual(5);
    }
    expect(groups.filter((g) => g.accuracy == null).every((g) => g.confirmed < 5)).toBe(true);
  });

  it('"Confirmar estas" nunca inclui as divergentes e "Está tudo certo" inclui todas', () => {
    const group = mockLibrary.review().groups.find((g) => g.divergent > 0)!;
    const detail = mockLibrary.reviewGroup(group.id);
    const divergent = new Set(detail.clusters.flatMap((c) => c.members.map((m) => m.id)));
    expect(detail.agree.some((id) => divergent.has(id))).toBe(false);
    expect(detail.clusters.reduce((n, c) => n + c.count, 0)).toBe(group.divergent);
    for (const id of divergent) expect(detail.all).toContain(id);
  });

  it('tirar do treino e esquecer o gênero voltam a "do arquivo" e são desfazíveis', () => {
    const row = mockLibrary.query(query('genre-unconfirmed')).rows[0]!;
    mockLibrary.setGenreState([row.id], 'confirmed');
    const res = mockLibrary.untrain([row.id]);
    expect(res.action?.description_key).toBe('history-genre-untrain');
    expect(res.rows[0]?.genre_state).toBe('file');
    expect(res.rows[0]?.genre).toBe(row.genre);
    mockLibrary.undo();
    expect(mockLibrary.query(query('genre-unconfirmed')).rows.some((r) => r.id === row.id)).toBe(false);

    const gid = mockLibrary.modelStatus().genres.find((g) => g.confirmed > 0)!.id;
    const forgot = mockLibrary.forget(gid);
    expect(forgot.action?.description_key).toBe('history-genre-forget');
    expect(forgot.rows.every((r) => r.genre_state === 'file')).toBe(true);
    mockLibrary.undo();
    mockLibrary.undo();
  });
});

describe('famílias e estilos (spec §11.2.4)', () => {
  it('agrupar cria a família, o treino mede família e estilo e a fila Refinar junta as faixas só da família', () => {
    const [sug] = suggestFamilies(mockLibrary.genres());
    expect(sug).toBeDefined();
    const target = sug!.existing ? { familyId: sug!.existing.id } : { familyName: sug!.name };
    const res = mockLibrary.genreGroup({ ...target, styles: sug!.styles.map((g) => g.id), duplicates: sug!.duplicates.map((g) => g.id) });
    expect(res.action?.description_key).toBe('history-genre-group');

    const genres = mockLibrary.genres();
    expect(stylesOf(genres, res.family).map((g) => g.id).sort()).toEqual(sug!.styles.map((g) => g.id).sort());

    mockLibrary.modelRefresh();
    const status = mockLibrary.modelStatus();
    expect(status.has_families).toBe(true);
    expect(status.refine).toBeGreaterThan(0);

    const queue = mockLibrary.refineQueue(res.family);
    expect(queue.total).toBe(status.refine);
    expect(queue.items.length).toBeGreaterThan(0);
    // Toda faixa da fila é da família, e o palpite aponta para um estilo dela.
    const styleNames = new Set(stylesOf(genres, res.family).map((g) => g.name));
    for (const item of queue.items) {
      expect(item.row.genre_id).toBe(res.family);
      if (item.guess) expect(styleNames.has(item.guess.genre)).toBe(true);
    }
    // A revisão traz a família com o acerto dela.
    expect(mockLibrary.review().families.some((f) => f.id === res.family)).toBe(true);
  });
});

describe('playlists manuais (spec §10)', () => {
  const ids = () => mockLibrary.query(query('all')).rows.slice(0, 4).map((r) => r.id);

  it('cria, adiciona, reordena, filtra pela playlist e desfaz tudo', () => {
    const [a, b, c] = ids() as [number, number, number];
    const { id } = mockLibrary.playlistCreate('Aquecimento', null, false);
    mockLibrary.playlistAddTracks(id, [a, b, c]);
    expect(mockLibrary.playlistList().find((p) => p.id === id)?.count).toBe(3);

    mockLibrary.playlistMoveTracks(id, [c], 0);
    const page = mockLibrary.query({ ...query('all'), playlist: id, sort: 'position' });
    expect(page.rows.map((r) => r.id)).toEqual([c, a, b]);

    mockLibrary.playlistRemoveTracks(id, [a]);
    expect(mockLibrary.playlistTracks(id)).toEqual([c, b]);
    mockLibrary.undo();
    expect(mockLibrary.playlistTracks(id)).toEqual([c, a, b]);
    mockLibrary.undo();
    mockLibrary.undo();
    mockLibrary.undo();
    mockLibrary.undo();
    expect(mockLibrary.playlistList().some((p) => p.id === id)).toBe(false);
  });

  it('apagar uma pasta leva as playlists de dentro e o desfazer traz de volta', () => {
    const folder = mockLibrary.playlistCreate('Sets', null, true).id;
    const inner = mockLibrary.playlistCreate('Sexta', folder, false).id;
    mockLibrary.playlistDelete(folder);
    expect(mockLibrary.playlistList().length).toBe(0);
    mockLibrary.undo();
    expect(mockLibrary.playlistList().map((p) => p.id).sort()).toEqual([folder, inner].sort());
    mockLibrary.undo();
    mockLibrary.undo();
  });
});
