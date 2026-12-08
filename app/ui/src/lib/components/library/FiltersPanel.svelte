<!-- Painel "Filtros" da barra da Biblioteca: BPM, tom, energia, nota mínima e gênero. Cada
     mudança vale na hora e aparece como chip sob a barra. A busca por texto continua à parte. -->
<script lang="ts">
  import { BPM_PRESETS, CAMELOT_KEYS, bpmBounds, bpmRangeOf, minRating, parseNum, ratingsFrom } from '../../filters';
  import { t } from '../../i18n';
  import { clearFilters, lib, setFilters } from '../../stores/library.svelte';
  import { activeCount } from '../../filters';

  const bounds = $derived(bpmBounds(lib.query.bpm_ranges));
  const rating = $derived(minRating(lib.query.ratings));
  const keys = $derived(lib.query.keys ?? []);
  const energy = $derived(lib.query.energy ?? null);
  const genreValue = $derived(lib.query.genres?.length === 1 ? String(lib.query.genres[0]) : lib.query.genres?.length ? 'many' : '');

  // Os campos de BPM guardam o que o DJ digita; só aplicam quando o texto vira número válido.
  let minText = $state('');
  let maxText = $state('');
  $effect(() => {
    minText = bounds?.min != null ? String(bounds.min) : '';
    maxText = bounds?.max != null ? String(bounds.max) : '';
  });
  let timer: ReturnType<typeof setTimeout> | undefined;
  function typed(): void {
    clearTimeout(timer);
    timer = setTimeout(() => setFilters({ bpm_ranges: bpmRangeOf(parseNum(minText), parseNum(maxText)) }), 350);
  }
  function preset(min: number | null, max: number | null): void {
    const on = bounds != null && bounds.min === min && bounds.max === max;
    setFilters({ bpm_ranges: on ? [] : bpmRangeOf(min, max) });
  }
  const presetLabel = (min: number | null, max: number | null): string =>
    min == null ? t('tb-filters-bpm-preset-low', { max: max ?? 0 }) : max == null ? t('tb-filters-bpm-preset-high', { min }) : t('tb-filters-bpm-preset-mid', { min, max });

  function toggleKey(k: string): void {
    setFilters({ keys: keys.includes(k) ? keys.filter((x) => x !== k) : [...keys, k] });
  }
  function setEnergy(lo: number, hi: number): void {
    setFilters({ energy: lo === 0 && hi === 0 ? null : [lo || 1, hi || 10] });
  }
  const eLo = $derived(energy ? Math.min(...energy) : 0);
  const eHi = $derived(energy ? Math.max(...energy) : 0);
</script>

<div class="filters">
  <section>
    <h4>{t('tb-filters-bpm')}</h4>
    <div class="pair">
      <label>
        <span>{t('tb-filters-bpm-min')}</span>
        <input class="num" inputmode="decimal" placeholder="60" bind:value={minText} oninput={typed} />
      </label>
      <label>
        <span>{t('tb-filters-bpm-max')}</span>
        <input class="num" inputmode="decimal" placeholder="180" bind:value={maxText} oninput={typed} />
      </label>
    </div>
    <div class="chips">
      {#each BPM_PRESETS as [min, max] (`${min}-${max}`)}
        <button class="chip num" aria-pressed={bounds != null && bounds.min === min && bounds.max === max} onclick={() => preset(min, max)}>{presetLabel(min, max)}</button>
      {/each}
    </div>
  </section>

  <section>
    <h4>{t('tb-filters-key')} <small>{t('tb-filters-key-hint')}</small></h4>
    <div class="keys">
      {#each CAMELOT_KEYS as k (k)}
        <button class="chip num" aria-pressed={keys.includes(k)} onclick={() => toggleKey(k)}>{k}</button>
      {/each}
    </div>
  </section>

  <section class="cols">
    <div>
      <h4>{t('tb-filters-energy')}</h4>
      <div class="pair">
        <label>
          <span>{t('tb-filters-energy-min')}</span>
          <select value={eLo} onchange={(e) => setEnergy(Number(e.currentTarget.value), eHi)}>
            <option value={0}>—</option>
            {#each Array.from({ length: 10 }, (_, i) => i + 1) as n (n)}<option value={n}>{n}</option>{/each}
          </select>
        </label>
        <label>
          <span>{t('tb-filters-energy-max')}</span>
          <select value={eHi} onchange={(e) => setEnergy(eLo, Number(e.currentTarget.value))}>
            <option value={0}>—</option>
            {#each Array.from({ length: 10 }, (_, i) => i + 1) as n (n)}<option value={n}>{n}</option>{/each}
          </select>
        </label>
      </div>
    </div>
    <label class="single">
      <h4>{t('tb-filters-rating')}</h4>
      <select value={rating ?? 0} onchange={(e) => setFilters({ ratings: ratingsFrom(Number(e.currentTarget.value)) })}>
        <option value={0}>{t('tb-filters-rating-any')}</option>
        {#each [1, 2, 3, 4, 5] as n (n)}<option value={n}>{t('tb-filters-rating-n', { count: n })}</option>{/each}
      </select>
    </label>
  </section>

  <section>
    <label class="single">
      <h4>{t('tb-filters-genre')}</h4>
      <select value={genreValue} onchange={(e) => setFilters({ genres: e.currentTarget.value && e.currentTarget.value !== 'many' ? [Number(e.currentTarget.value)] : [] })}>
        <option value="">{t('tb-filters-genre-any')}</option>
        {#if genreValue === 'many'}<option value="many">{t('tb-filters-genre-many', { count: lib.query.genres?.length ?? 0 })}</option>{/if}
        {#each lib.genres as g (g.id)}<option value={String(g.id)}>{g.parent != null ? '  ' : ''}{g.name}</option>{/each}
      </select>
    </label>
  </section>

  <footer>
    <button class="clear" disabled={!activeCount(lib.query)} onclick={clearFilters}>{t('tb-filters-clear')}</button>
  </footer>
</div>

<style>
  .filters {
    width: 352px;
    max-width: 100%;
    padding: 4px 6px 2px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  h4 {
    margin: 0 0 6px;
    color: var(--text-dim);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  h4 small {
    margin-left: 6px;
    font-size: 11px;
    font-weight: 400;
    letter-spacing: 0;
    text-transform: none;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 11.5px;
  }
  label.single h4 {
    margin: 0;
  }
  input,
  select {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12px;
  }
  input:focus,
  select:focus {
    outline: none;
    border-color: var(--accent);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 8px;
  }
  .keys {
    display: grid;
    grid-template-rows: repeat(2, auto);
    grid-template-columns: repeat(12, 1fr);
    grid-auto-flow: column;
    gap: 4px;
  }
  .chip {
    padding: 3px 8px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    color: var(--text-muted);
    font-size: 11.5px;
    cursor: pointer;
  }
  .keys .chip {
    padding: 4px 0;
    border-radius: var(--radius-sm);
    text-align: center;
    font-size: 11px;
  }
  .chip:hover {
    color: var(--text);
  }
  .chip[aria-pressed='true'] {
    border-color: var(--accent);
    color: var(--accent);
  }
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    padding-top: 6px;
    border-top: 1px solid var(--border);
  }
  .clear {
    background: none;
    border: 0;
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .clear:hover:not(:disabled) {
    color: var(--accent);
  }
  .clear:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
