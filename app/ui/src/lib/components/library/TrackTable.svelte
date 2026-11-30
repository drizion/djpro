<!-- Tabela virtualizada (spec §10.1): só desenha as linhas visíveis e carrega páginas sob demanda,
     para ficar fluida com 100 mil faixas. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../ui/Icon.svelte';
  import Stars from '../Stars.svelte';
  import { t } from '../../i18n';
  import type { SortColumn } from '../../ipc';
  import {
    applyEdits,
    ensureRange,
    isSelected,
    lib,
    rowAt,
    select,
    toggleSort,
  } from '../../stores/library.svelte';

  const ROW = 30;
  const OVERSCAN = 10;

  let viewport = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let height = $state(600);

  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const last = $derived(Math.min(lib.total - 1, Math.ceil((scrollTop + height) / ROW) + OVERSCAN));
  const indices = $derived(
    lib.total > 0 ? Array.from({ length: Math.max(0, last - first + 1) }, (_, i) => first + i) : [],
  );

  $effect(() => {
    const [a, b] = [first, last];
    // `untrack`: carregar páginas não deve re-disparar este efeito.
    if (lib.total > 0) untrack(() => ensureRange(a, b));
  });

  // Ao trocar de consulta, volta ao topo.
  $effect(() => {
    void lib.query.view;
    void lib.query.genre;
    void lib.query.search;
    if (viewport) viewport.scrollTop = 0;
  });

  const cols: { key: SortColumn | null; label: string; cls: string }[] = [
    { key: 'title', label: 'col-title', cls: 'c-title' },
    { key: 'artist', label: 'col-artist', cls: 'c-artist' },
    { key: 'genre', label: 'col-genre', cls: 'c-genre' },
    { key: 'bpm', label: 'col-bpm', cls: 'c-bpm' },
    { key: 'key', label: 'col-key', cls: 'c-key' },
    { key: 'rating', label: 'col-rating', cls: 'c-rating' },
    { key: 'duration', label: 'col-duration', cls: 'c-dur' },
    { key: 'format', label: 'col-format', cls: 'c-fmt' },
  ];

  function duration(ms: number | null): string {
    if (ms == null) return '';
    const s = Math.round(ms / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  }

  /** Mantém a linha `index` visível ao navegar pelo teclado. */
  export function reveal(index: number): void {
    if (!viewport) return;
    const top = index * ROW;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + ROW > viewport.scrollTop + height) viewport.scrollTop = top + ROW - height;
  }
</script>

<div class="table" role="grid" aria-rowcount={lib.total}>
 <div class="inner">
  <div class="head" role="row">
    <span class="c-dot"></span>
    {#each cols as c (c.label)}
      <button
        class={c.cls}
        class:sorted={lib.query.sort === c.key}
        role="columnheader"
        onclick={() => c.key && toggleSort(c.key)}
      >
        {t(c.label)}
        {#if lib.query.sort === c.key}
          <span class="arrow" class:desc={lib.query.descending}><Icon name="down" size={12} stroke={2.5} /></span>
        {/if}
      </button>
    {/each}
  </div>

  <div
    class="viewport"
    bind:this={viewport}
    bind:clientHeight={height}
    onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
  >
    <div class="spacer" style:height="{lib.total * ROW}px">
      {#each indices as i (i)}
        {@const r = rowAt(i)}
        <div
          class="row"
          class:odd={i % 2 === 1}
          class:sel={r && isSelected(r.id)}
          class:missing={r?.status === 'missing'}
          style:top="{i * ROW}px"
          role="row"
          tabindex="-1"
          aria-selected={r ? isSelected(r.id) : false}
          onmousedown={(e) => select(i, { toggle: e.ctrlKey || e.metaKey, range: e.shiftKey })}
        >
          {#if r}
            <span class="c-dot">{#if r.dirty}<i class="dirty" title={t('inspector-not-written')}></i>{/if}</span>
            <span class="c-title">{r.title ?? r.rel_path.split('/').pop()}</span>
            <span class="c-artist muted">{r.artist ?? ''}</span>
            <span class="c-genre">
              {#if r.genre}<i class="g" style:background={r.genre_color ?? 'var(--text-dim)'}></i>{r.genre}{/if}
            </span>
            <span class="c-bpm num">{r.bpm != null ? r.bpm.toFixed(2) : '—'}</span>
            <span class="c-key num muted">{r.key ?? ''}</span>
            <span class="c-rating">
              <Stars value={r.rating} onchange={(n) => applyEdits([{ field: 'rating', value: String(n) }], [r.id])} />
            </span>
            <span class="c-dur num muted">{duration(r.duration_ms)}</span>
            <span class="c-fmt num" class:warn={r.format === 'mp3' && (r.bitrate ?? 320) < 256} class:bad={r.status === 'corrupt'}>
              {r.format.toUpperCase()}{r.format === 'mp3' && r.bitrate ? ` ${r.bitrate}` : ''}
            </span>
          {:else}
            <span class="loading"></span>
          {/if}
        </div>
      {/each}
    </div>
    {#if lib.total === 0 && !lib.loading}
      <p class="empty">{t('lib-empty')}</p>
    {/if}
  </div>
 </div>
</div>

<style>
  /* Larguras mínimas das colunas somadas: abaixo disso a tabela rola na horizontal em vez
     de passar por cima dos painéis vizinhos. */
  .table {
    min-width: 0;
    min-height: 0;
    overflow-x: auto;
    overflow-y: hidden;
  }
  .inner {
    display: grid;
    grid-template-rows: 28px 1fr;
    height: 100%;
    min-width: 740px;
    min-height: 0;
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: 22px minmax(120px, 2fr) minmax(90px, 1.4fr) 110px 64px 44px 90px 54px 72px;
    align-items: center;
    column-gap: 8px;
    padding: 0 12px 0 4px;
  }
  .head {
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
  }
  .head button {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    background: none;
    border: 0;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
    cursor: pointer;
    text-align: left;
  }
  .head button.sorted {
    color: var(--accent);
  }
  .arrow {
    display: flex;
  }
  .arrow:not(.desc) {
    transform: rotate(180deg);
  }
  .viewport {
    position: relative;
    overflow-y: auto;
    min-height: 0;
  }
  .spacer {
    position: relative;
  }
  .row {
    position: absolute;
    left: 0;
    right: 0;
    height: 30px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 40%, transparent);
    cursor: default;
    outline: none;
  }
  .row span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .row.odd {
    background: color-mix(in srgb, var(--surface-1) 45%, transparent);
  }
  .row:hover {
    background: var(--surface-1);
  }
  .row.sel {
    background: color-mix(in srgb, var(--accent) 14%, var(--bg));
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .row.missing {
    opacity: 0.5;
  }
  .muted {
    color: var(--text-muted);
  }
  .c-title {
    font-weight: 500;
  }
  .c-genre {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .g {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }
  .c-dot {
    display: flex;
    justify-content: center;
  }
  .dirty {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warning);
  }
  .c-fmt {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .c-fmt.warn {
    color: var(--warning);
  }
  .c-fmt.bad {
    color: var(--danger);
  }
  .loading {
    grid-column: 2 / -1;
    height: 8px;
    border-radius: 4px;
    background: var(--surface-2);
  }
  .empty {
    position: absolute;
    inset: 40% 0 auto;
    text-align: center;
    color: var(--text-muted);
  }
</style>
