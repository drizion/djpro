<!-- Inspetor (spec §10.1, §10.3): edita uma faixa ou várias. Em lote, campos com valores diferentes
     aparecem como ‹vários›; só o campo alterado é gravado, em todas as selecionadas. -->
<script lang="ts">
  import Stars from '../Stars.svelte';
  import CoverPanel from './CoverPanel.svelte';
  import SimilarPanel from './SimilarPanel.svelte';
  import Icon from '../ui/Icon.svelte';
  import { t } from '../../i18n';
  import { ipc, type Field, type GenreOdds, type TrackRow } from '../../ipc';
  import {
    acceptSuggestions,
    analyzeEnergy,
    analyzeKey,
    confirmGenres,
    doubtGenres,
    energySuggestionFor,
    genreConfirmed,
    genreSuggestionFor,
    genreUnconfirmed,
    suggestionText,
    applyEdits,
    keySuggestionFor,
    keyValue,
    lib,
    rejectSuggestions,
    selectedRows,
    suggestionFor,
  } from '../../stores/library.svelte';

  let { onhistory }: { onhistory: (row: TrackRow) => void } = $props();

  const rows = $derived(Object.keys(lib.selected).length ? selectedRows() : []);
  const single = $derived(rows.length === 1 ? rows[0] : undefined);

  /** Valor comum do campo nas selecionadas, ou `undefined` se forem diferentes. */
  function common(f: Field): string | undefined {
    const values = new Set(rows.map((r) => valueOf(r, f)));
    return values.size === 1 ? [...values][0] : undefined;
  }

  function valueOf(r: TrackRow, f: Field): string {
    const v = f === 'key' ? r.key : f === 'bpm' ? (r.bpm != null ? r.bpm.toFixed(2) : null) : r[f];
    return v == null ? '' : String(v);
  }

  /** Faixas e valor de cada campo no instante em que o usuário começou a editar. A gravação
   *  (ao sair do campo) vale para elas, mesmo que a seleção já tenha mudado: clicar em outra
   *  faixa tira o foco do campo, e a edição não pode cair na faixa nova. */
  const focusSnap: Partial<Record<Field, { ids: number[]; before: string | undefined }>> = {};

  function begin(f: Field): void {
    focusSnap[f] = { ids: rows.map((r) => r.id), before: common(f) };
  }

  async function commit(f: Field, el: HTMLInputElement): Promise<void> {
    const snap = focusSnap[f] ?? { ids: rows.map((r) => r.id), before: common(f) };
    delete focusSnap[f];
    const before = snap.before;
    const value = el.value;
    // Em lote, campo vazio que já mostrava ‹vários› não deve apagar nada.
    if (before === undefined && value === '') return;
    if (before === value) return;
    await applyEdits([{ field: f, value: value === '' ? null : value }], snap.ids);
  }

  function onkey(e: KeyboardEvent): void {
    const el = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') el.blur();
    if (e.key === 'Escape') {
      el.value = el.defaultValue;
      el.blur();
    }
  }

  const textFields: { f: Field; mono?: boolean; half?: boolean }[] = [
    { f: 'title' },
    { f: 'artist' },
    { f: 'version' },
    { f: 'album' },
  ];
  /** Sugestão de BPM do módulo para a faixa (só com uma faixa selecionada). */
  const sug = $derived(single ? suggestionFor(single.id) : undefined);
  const sugValue = $derived(sug ? Number(sug.value_json) : 0);
  const sugAlternatives = $derived(
    sug?.alternatives_json ? (JSON.parse(sug.alternatives_json) as [number, number][]).map(([v]) => v) : [],
  );
  /** Sugestão de tom do módulo (só com uma faixa selecionada). */
  const keySug = $derived(single ? keySuggestionFor(single.id) : undefined);
  const keyAlternatives = $derived(
    keySug?.alternatives_json
      ? (JSON.parse(keySug.alternatives_json) as [string, number][]).filter(([, c]) => c >= 0.2).map(([v]) => v)
      : [],
  );
  const energySug = $derived(single ? energySuggestionFor(single.id) : undefined);
  /** Sugestão de gênero: para faixa sem gênero ou com gênero que o DJ ainda não confirmou (troca). */
  const genreSug = $derived(single && !genreConfirmed(single) ? genreSuggestionFor(single.id) : undefined);
  /** Probabilidades do modelo para a faixa (spec §11.2.2): aparecem também quando o modelo
   *  concorda com o gênero atual, caso em que não há sugestão guardada. */
  let odds = $state<GenreOdds | null>(null);
  let oddsReq = 0;
  $effect(() => {
    // Refaz quando muda a faixa, o gênero ou o estado dele (ex.: depois de aceitar ou recusar).
    const id = single && !genreConfirmed(single) ? single.id : undefined;
    void single?.genre;
    void single?.genre_state;
    void genreSug;
    const req = ++oddsReq;
    if (id === undefined) {
      odds = null;
      return;
    }
    ipc
      .genreOdds(id)
      .then((o) => {
        if (req === oddsReq) odds = o;
      })
      .catch(() => {
        if (req === oddsReq) odds = null;
      });
  });
  const oddsGuess = $derived(odds?.guess ?? null);
  /** Alternativas com porcentagem visível (as que somam menos de 5% só poluem). */
  const oddsAlternatives = $derived((oddsGuess?.alternatives ?? []).filter(([, c]) => c >= 0.05).slice(0, 3));
  const oddsAgrees = $derived(
    !!oddsGuess && !!single?.genre && oddsGuess.genre.toLowerCase() === single.genre.toLowerCase(),
  );
  /** Alternativas da sugestão guardada, com a confiança de cada uma. */
  const genreSugAlternatives = $derived.by((): [string, number][] => {
    try {
      const all = genreSug?.alternatives_json ? (JSON.parse(genreSug.alternatives_json) as [string, number][]) : [];
      return all.filter(([, c]) => c >= 0.05).slice(0, 3);
    } catch {
      return [];
    }
  });
  const pct = (c: number): string => `${Math.round(c * 100)}%`;

  /** Aplica o gênero escolhido e o confirma (o DJ olhou a faixa e decidiu). */
  async function useGenre(name: string): Promise<void> {
    if (!single) return;
    const id = single.id;
    if (single.genre?.toLowerCase() !== name.toLowerCase()) await applyEdits([{ field: 'genre', value: name }], [id]);
    await confirmGenres([id]);
  }
  /** Selecionadas com gênero que ainda espera o aval do DJ (spec §11.2.2). */
  const unconfirmed = $derived(rows.filter(genreUnconfirmed));
  const notDoubtful = $derived(unconfirmed.filter((r) => r.genre_state !== 'doubtful'));
  const ratingCommon = $derived(rows.length ? common('rating') : undefined);
</script>

<aside class="inspector">
  {#if !rows.length}
    <p class="empty">{t('inspector-empty')}</p>
  {:else}
    <header>
      {#if !single}<span class="badge">{t('inspector-batch')}</span>{/if}
      <h2>{single ? (single.title ?? single.rel_path.split('/').pop()) : t('inspector-tracks', { count: rows.length })}</h2>
      {#if single?.artist}<p class="muted">{single.artist}</p>{/if}
    </header>

    <CoverPanel {rows} />

    {#key rows.map((r) => `${r.id}:${valueOf(r, 'title')}${valueOf(r, 'genre')}${valueOf(r, 'bpm')}${r.rating}`).join()}
      {#each textFields as { f } (f)}
        {@const v = common(f)}
        <label>
          <span>{t(`field-${f}`)}</span>
          <input
            value={v ?? ''}
            placeholder={v === undefined ? t('inspector-various') : ''}
            onkeydown={onkey}
            onfocus={() => begin(f)}
            onblur={(e) => commit(f, e.currentTarget)}
          />
        </label>
      {/each}

      <label>
        <span>{t('field-genre')}</span>
        <input
          list="genre-options"
          value={common('genre') ?? ''}
          placeholder={common('genre') === undefined ? t('inspector-various') : ''}
          onkeydown={onkey}
          onfocus={() => begin('genre')}
          onblur={(e) => commit('genre', e.currentTarget)}
        />
        <datalist id="genre-options">
          {#each lib.genres as g (g.id)}<option value={g.name}></option>{/each}
        </datalist>
      </label>

      {#if unconfirmed.length}
        <div class="gstate" class:dbt={single?.genre_state === 'doubtful'}>
          <span class="gtext" title={single ? t(`genre-state-${single.genre_state}-hint`) : undefined}>
            {single ? t(`genre-state-${single.genre_state}`) : t('genre-state-batch', { count: unconfirmed.length })}
          </span>
          <button class="ok" title={t('genre-confirm-hint')} onclick={() => confirmGenres(unconfirmed.map((r) => r.id))}>
            {single ? t('genre-confirm') : t('genre-confirm-all')}
          </button>
          {#if notDoubtful.length}
            <button title={t('genre-doubt-hint')} onclick={() => doubtGenres(notDoubtful.map((r) => r.id))}>
              {t('genre-doubt')}
            </button>
          {/if}
        </div>
      {/if}

      <div class="pair">
        {#each ['bpm', 'key', 'year'] as const as f (f)}
          {@const v = common(f)}
          <label>
            <span>{t(`field-${f}`)}</span>
            <input
              class="num"
              value={v ?? ''}
              placeholder={v === undefined ? t('inspector-various') : ''}
              inputmode={f === 'key' ? 'text' : 'decimal'}
              onkeydown={onkey}
              onfocus={() => begin(f)}
              onblur={(e) => commit(f, e.currentTarget)}
            />
          </label>
        {/each}
      </div>

      {#if sug}
        <div class="sug">
          <span class="spark"><Icon name="sparkle" size={14} /></span>
          <span class="val num">{sugValue.toFixed(2)}</span>
          <span class="conf num">{Math.round(sug.confidence * 100)}%</span>
          <button class="ok" onclick={() => acceptSuggestions([sug.id])}>{t('bpm-accept')}</button>
          {#each sugAlternatives as alt (alt)}
            <button title={t('bpm-use-alternative')} onclick={() => acceptSuggestions([sug.id], alt.toFixed(2))}>
              {alt.toFixed(0)}
            </button>
          {/each}
          <button class="x" aria-label={t('bpm-reject')} title={t('bpm-reject')} onclick={() => rejectSuggestions([sug.id])}>
            <Icon name="x" size={12} />
          </button>
        </div>
      {/if}

      {#if genreSug}
        <div class="sug" title={t('genre-sug-hint', { percent: Math.round(genreSug.confidence * 100) })}>
          <span class="spark"><Icon name="sparkle" size={14} /></span>
          <span class="val">{suggestionText(genreSug)}</span>
          <span class="conf num">{Math.round(genreSug.confidence * 100)}%</span>
          <button class="ok" onclick={() => acceptSuggestions([genreSug.id], undefined, true)}>
            {single?.genre ? t('genre-sug-swap') : t('bpm-accept')}
          </button>
          {#each genreSugAlternatives as [alt, c] (alt)}
            <button title={t('genre-sug-use')} onclick={() => acceptSuggestions([genreSug.id], alt, true)}>
              {alt} <span class="pct num">{pct(c)}</span>
            </button>
          {/each}
          <button class="x" aria-label={t('genre-sug-reject')} title={t('genre-sug-reject')} onclick={() => rejectSuggestions([genreSug.id])}>
            <Icon name="x" size={12} />
          </button>
        </div>
      {/if}

      {#if single && !genreSug && !genreConfirmed(single) && odds}
        {#if oddsGuess}
          <div class="sug" class:agree={oddsAgrees} title={t('genre-sug-hint', { percent: Math.round(oddsGuess.confidence * 100) })}>
            <span class="spark"><Icon name="sparkle" size={14} /></span>
            {#if oddsAgrees}<span class="muted">{t('genre-odds-agree')}</span>{/if}
            <span class="val">{oddsGuess.genre}</span>
            <span class="conf num">{pct(oddsGuess.confidence)}</span>
            {#if !oddsAgrees}
              <button class="ok" onclick={() => useGenre(oddsGuess.genre)}>
                {single.genre ? t('genre-sug-swap') : t('bpm-accept')}
              </button>
            {/if}
            {#if oddsAlternatives.length}
              <span class="lab">{t('genre-odds-others')}</span>
              {#each oddsAlternatives as [alt, c] (alt)}
                <button title={t('genre-sug-use')} onclick={() => useGenre(alt)}>
                  {alt} <span class="pct num">{pct(c)}</span>
                </button>
              {/each}
            {/if}
          </div>
        {:else if !odds.ready}
          <p class="odds-hint">{t('genre-odds-no-model')}</p>
        {:else if !odds.analyzed}
          <p class="odds-hint">{t('genre-odds-no-timbre')}</p>
        {/if}
      {/if}

      {#if keySug}
        <div class="sug" title={t('key-suggestion')}>
          <span class="spark"><Icon name="music" size={14} /></span>
          <span class="val num">{keyValue(keySug)}</span>
          <span class="conf num">{Math.round(keySug.confidence * 100)}%</span>
          <button class="ok" onclick={() => acceptSuggestions([keySug.id])}>{t('bpm-accept')}</button>
          {#each keyAlternatives as alt (alt)}
            <button title={t('key-use-alternative')} onclick={() => acceptSuggestions([keySug.id], alt)}>{alt}</button>
          {/each}
          <button class="x" aria-label={t('key-reject')} title={t('key-reject')} onclick={() => rejectSuggestions([keySug.id])}>
            <Icon name="x" size={12} />
          </button>
        </div>
      {:else if single && !single.key && !lib.keyJob}
        <button class="analyze-key" onclick={() => analyzeKey([single.id])}>
          <Icon name="music" size={13} /> {t('key-analyze')}
        </button>
      {/if}

      {#if single}
        <div class="energy">
          <span>{t('field-energy')}</span>
          <div class="energy-row">
          {#if energySug}
            <div class="sug">
              <span class="spark"><Icon name="sparkle" size={14} /></span>
              <span class="val num">{energySug.value_json}</span>
              <button class="ok" onclick={() => acceptSuggestions([energySug.id])}>{t('bpm-accept')}</button>
              <button class="x" aria-label={t('energy-reject')} title={t('energy-reject')} onclick={() => rejectSuggestions([energySug.id])}>
                <Icon name="x" size={12} />
              </button>
            </div>
          {:else if single.energy != null}
            <span class="num">{single.energy}<span class="muted"> / 10</span></span>
          {:else if !lib.energyJob}
            <button class="analyze-key" title={t('energy-analyze-hint')} onclick={() => analyzeEnergy([single.id])}>
              <Icon name="sparkle" size={13} /> {t('energy-analyze')}
            </button>
          {/if}
          {#if single.lufs != null}
            <span class="lufs num muted" title={t('energy-lufs-hint')}>{t('energy-lufs', { lufs: single.lufs.toFixed(1) })}</span>
          {/if}
          </div>
        </div>
      {/if}

      <div class="rating">
        <span>{t('field-rating')}</span>
        <Stars
          size={20}
          value={Number(ratingCommon ?? 0)}
          various={ratingCommon === undefined}
          onchange={(n) => applyEdits([{ field: 'rating', value: String(n) }])}
        />
        {#if ratingCommon === undefined}<em class="muted">{t('inspector-various')}</em>{/if}
      </div>

      <label>
        <span>{t('field-comment')}</span>
        <input
          value={common('comment') ?? ''}
          placeholder={common('comment') === undefined ? t('inspector-various') : ''}
          onkeydown={onkey}
          onfocus={() => begin('comment')}
          onblur={(e) => commit('comment', e.currentTarget)}
        />
      </label>
    {/key}

    {#if single}
      <div class="file">
        <span>{t('inspector-file')}</span>
        <code>{single.rel_path}</code>
        {#if single.dirty}<p class="dirty"><i></i>{t('inspector-not-written')}</p>{/if}
        <button class="link" onclick={() => onhistory(single)}>
          <Icon name="history" /> {t('inspector-history')}
        </button>
      </div>
    {/if}
    <SimilarPanel {rows} />
  {/if}
</aside>

<style>
  .inspector {
    position: relative;
    box-sizing: border-box;
    height: 100%;
    overflow-y: auto;
    padding: 16px;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
  }
  .empty {
    margin-top: 40%;
    text-align: center;
    color: var(--text-dim);
  }
  header {
    margin-bottom: 12px;
  }
  .badge {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--accent);
  }
  h2 {
    margin: 4px 0 2px;
    font-size: 16px;
    overflow-wrap: anywhere;
  }
  .muted {
    margin: 0;
    color: var(--text-muted);
  }
  label,
  .rating,
  .energy,
  .file {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin-bottom: 12px;
  }
  label > span,
  .rating > span,
  .energy > span,
  .file > span {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  input {
    min-width: 0;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    user-select: text;
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
  input::placeholder {
    color: var(--text-dim);
  }
  input.num {
    font-family: var(--font-mono);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .sug {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: -4px 0 12px;
    padding: 5px 8px;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    border: 1px dashed color-mix(in srgb, var(--accent) 50%, transparent);
    border-radius: var(--radius-md);
    font-size: 12px;
  }
  /* Estado do gênero: ainda não confirmado pelo DJ (não ensina o módulo). */
  .gstate {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: -4px 0 12px;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .gstate.dbt .gtext {
    color: var(--warning);
  }
  .gstate .gtext {
    margin-right: auto;
  }
  .gstate button {
    padding: 1px 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
  .gstate button:hover,
  .gstate .ok {
    color: var(--accent);
    border-color: var(--accent);
  }
  .sug.agree {
    border-style: solid;
  }
  .sug .muted {
    color: var(--text-muted);
  }
  .sug .lab {
    flex-basis: 100%;
    color: var(--text-dim);
    font-size: 11px;
  }
  .sug .val,
  .sug .muted,
  .sug button {
    white-space: nowrap;
  }
  .sug .pct {
    color: var(--text-dim);
  }
  .odds-hint {
    margin: -4px 0 12px;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .sug .spark {
    display: flex;
    color: var(--accent);
  }
  .sug .conf {
    color: var(--text-muted);
  }
  .sug button {
    padding: 1px 7px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
  .sug button:hover {
    color: var(--accent);
    border-color: var(--accent);
  }
  .sug .ok {
    margin-left: auto;
    color: var(--accent);
    border-color: var(--accent);
  }
  .energy-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 26px;
    font-size: 12px;
  }
  .energy .sug {
    flex: 1;
  }
  .lufs {
    margin-left: auto;
  }
  .analyze-key {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    justify-self: start;
    padding: 0;
    background: none;
    border: 0;
    color: var(--accent);
    font-size: 12px;
    cursor: pointer;
  }
  .sug .x {
    display: flex;
    padding: 2px;
  }
  .rating em {
    font-size: 11px;
    font-style: normal;
  }
  code {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .dirty {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 0 0;
    font-size: 11.5px;
    color: var(--warning);
  }
  .dirty i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warning);
  }
  .link {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 12px;
  }
  .link:hover {
    color: var(--accent);
  }
</style>
