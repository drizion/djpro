<!-- Tabela virtualizada (spec §10.1): só desenha as linhas visíveis e carrega páginas sob demanda,
     para ficar fluida com 100 mil faixas. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../ui/Icon.svelte';
  import Stars from '../Stars.svelte';
  import { t } from '../../i18n';
  import { trackMenu } from '../../menus';
  import { showMenu } from '../../stores/contextMenu.svelte';
  import type { SortColumn } from '../../ipc';
  import {
    applyEdits,
    ensureRange,
    drag,
    inManualOrder,
    isSelected,
    moveInPlaylist,
    acceptSuggestions,
    confirmGenres,
    coverUrl,
    genreConfirmed,
    genreUnconfirmed,
    lib,
    reanalyzeBpm,
    rowAt,
    select,
    suggestionFor,
    keySuggestionFor,
    energySuggestionFor,
    genreSuggestionFor,
    suggestionText,
    keyValue,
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
    { key: 'energy', label: 'col-energy', cls: 'c-energy' },
    { key: 'rating', label: 'col-rating', cls: 'c-rating' },
    { key: 'duration', label: 'col-duration', cls: 'c-dur' },
    { key: 'format', label: 'col-format', cls: 'c-fmt' },
  ];

  /** Linha antes da qual o bloco arrastado cai (reordenar a playlist aberta); `null` = não há alvo. */
  let dropAt = $state<number | null>(null);
  let pendingSelect: number | null = null;

  function dragStart(e: DragEvent, i: number): void {
    const r = rowAt(i);
    if (!r) return e.preventDefault();
    drag.ids = isSelected(r.id) ? Object.keys(lib.selected).map(Number) : [r.id];
    e.dataTransfer?.setData('text/plain', drag.ids.join(','));
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copyMove';
  }

  function dragOver(e: DragEvent, i: number): void {
    if (!inManualOrder() || !drag.ids.length) return;
    e.preventDefault();
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    dropAt = e.clientY < box.top + box.height / 2 ? i : i + 1;
  }

  function drop(e: DragEvent): void {
    e.preventDefault();
    const at = dropAt;
    const playlist = lib.query.playlist;
    dropAt = null;
    if (at == null || playlist == null || !drag.ids.length) return;
    // O bloco sai de onde está: as linhas dele antes do alvo não contam na posição final.
    let before = 0;
    for (let k = 0; k < at; k++) {
      const id = rowAt(k)?.id;
      if (id != null && drag.ids.includes(id)) before++;
    }
    void moveInPlaylist(playlist, drag.ids, at - before);
  }

  function dragEnd(): void {
    pendingSelect = null;
    drag.ids = [];
    dropAt = null;
  }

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
    {#if lib.query.playlist != null}
      <button
        class="c-dot ord"
        class:sorted={lib.query.sort === 'position'}
        title={t('playlist-order')}
        aria-label={t('playlist-order')}
        onclick={() => toggleSort('position')}
      >#</button>
    {:else}
      <span class="c-dot"></span>
    {/if}
    <span class="c-art"></span>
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
          class:drop-before={dropAt === i}
          class:drop-after={dropAt === i + 1 && i === lib.total - 1}
          draggable={r ? 'true' : 'false'}
          ondragstart={(e) => dragStart(e, i)}
          ondragover={(e) => dragOver(e, i)}
          ondrop={drop}
          ondragend={dragEnd}
          style:top="{i * ROW}px"
          role="row"
          tabindex="-1"
          aria-selected={r ? isSelected(r.id) : false}
          onmousedown={(e) => {
            if (e.button !== 0) return;
            const mods = { toggle: e.ctrlKey || e.metaKey, range: e.shiftKey };
            // Linha já selecionada, sem Ctrl/Shift: pode ser o começo de um arrastar do bloco todo.
            // Só vira seleção simples se soltar sem arrastar (`onmouseup`).
            if (r && isSelected(r.id) && !mods.toggle && !mods.range) pendingSelect = i;
            else select(i, mods);
          }}
          onmouseup={() => {
            if (pendingSelect === i) select(i);
            pendingSelect = null;
          }}
          oncontextmenu={(e) => r && showMenu(e, trackMenu(r))}
        >
          {#if r}
            <span class="c-dot">{#if r.dirty}<i class="dirty" title={t('inspector-not-written')}></i>{/if}</span>
            {@const cover = coverUrl(r.artwork)}
            <span class="c-art">{#if cover}<img src={cover} alt="" loading="lazy" draggable="false" />{/if}</span>
            <span class="c-title">{r.title ?? r.rel_path.split('/').pop()}</span>
            <span class="c-artist muted">{r.artist ?? ''}</span>
            {@const gsug = genreConfirmed(r) ? undefined : genreSuggestionFor(r.id)}
            {#if gsug}
              <span
                class="c-genre sug"
                title={r.genre
                  ? t('genre-sug-swap-hint', { current: r.genre, percent: Math.round(gsug.confidence * 100) })
                  : t('genre-sug-hint', { percent: Math.round(gsug.confidence * 100) })}
              >
                <Icon name="sparkle" size={12} />
                <span class="gname">{suggestionText(gsug)}</span>
                <button
                  class="mini ok"
                  aria-label={t('bpm-accept')}
                  title={t('bpm-accept')}
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={() => acceptSuggestions([gsug.id], undefined, true)}
                ><Icon name="check" size={12} stroke={2.5} /></button>
              </span>
            {:else}
              <span class="c-genre" class:unconfirmed={genreUnconfirmed(r)} title={r.genre ? t(`genre-state-${r.genre_state}-hint`) : undefined}>
                {#if r.genre}
                  <i class="g" class:open={genreUnconfirmed(r)} style:--gc={r.genre_color ?? 'var(--text-dim)'}></i>
                  <span class="gname">{r.genre}</span>
                  {#if genreUnconfirmed(r)}
                    <button
                      class="mini ok confirm"
                      aria-label={t('genre-confirm')}
                      title={t('genre-confirm')}
                      onmousedown={(e) => e.stopPropagation()}
                      onclick={() => confirmGenres([r.id])}
                    ><Icon name="check" size={12} stroke={2.5} /></button>
                  {/if}
                {/if}
              </span>
            {/if}
            {@const sug = r.bpm == null ? suggestionFor(r.id) : undefined}
            {#if sug}
              <span class="c-bpm sug num" title={t('bpm-suggested-hint', { percent: Math.round(sug.confidence * 100) })}>
                <Icon name="sparkle" size={12} />
                <span>{Number.isInteger(Number(sug.value_json)) ? Number(sug.value_json) : Number(sug.value_json).toFixed(1)}</span>
                <button
                  class="mini ok"
                  aria-label={t('bpm-accept')}
                  title={t('bpm-accept')}
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={() => acceptSuggestions([sug.id])}
                ><Icon name="check" size={12} stroke={2.5} /></button>
                <button
                  class="mini"
                  aria-label={t('gar-bpm-redetect')}
                  title={t('gar-bpm-redetect-hint')}
                  disabled={!!lib.bpmJob}
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={() => reanalyzeBpm(r.id)}
                ><Icon name="reset" size={12} /></button>
              </span>
            {:else}
              <span class="c-bpm num">{r.bpm != null ? r.bpm.toFixed(2) : '—'}</span>
            {/if}
            {@const ksug = r.key ? undefined : keySuggestionFor(r.id)}
            {#if ksug}
              <span class="c-key sug num" title={t('key-suggested-hint', { percent: Math.round(ksug.confidence * 100) })}>
                <span>{keyValue(ksug)}</span>
                <button
                  class="mini ok"
                  aria-label={t('bpm-accept')}
                  title={t('bpm-accept')}
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={() => acceptSuggestions([ksug.id])}
                ><Icon name="check" size={12} stroke={2.5} /></button>
              </span>
            {:else}
              <span class="c-key num muted">{r.key ?? ''}</span>
            {/if}
            {@const esug = r.energy == null ? energySuggestionFor(r.id) : undefined}
            {#if esug}
              <span class="c-energy sug num" title={t('energy-suggested-hint')}>
                <span>{esug.value_json}</span>
                <button
                  class="mini ok"
                  aria-label={t('bpm-accept')}
                  title={t('bpm-accept')}
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={() => acceptSuggestions([esug.id])}
                ><Icon name="check" size={12} stroke={2.5} /></button>
              </span>
            {:else}
              <span class="c-energy num" title={r.lufs != null ? t('energy-lufs', { lufs: r.lufs.toFixed(1) }) : undefined}>
                {#if r.energy != null}
                  <i class="ebar" style:--e="{r.energy * 10}%"></i>{r.energy}
                {/if}
              </span>
            {/if}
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
    min-width: 866px;
    min-height: 0;
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: 22px 24px minmax(120px, 2fr) minmax(90px, 1.4fr) 110px 96px 44px 54px 90px 54px 72px;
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
  .row.drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .row.drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .ord {
    font: inherit;
    color: var(--text-dim);
    padding: 0;
  }
  .ord.sorted {
    color: var(--accent);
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
    box-sizing: border-box;
    background: var(--gc);
  }
  /* Gênero que o DJ ainda não confirmou: bolinha vazada (spec §11.2.2). */
  .g.open {
    background: transparent;
    border: 1.5px solid var(--gc);
  }
  .c-genre .gname {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .c-genre.unconfirmed .gname {
    color: var(--text-muted);
  }
  /* "Está certo" só aparece com o mouse na linha, para não poluir a tabela. */
  .mini.confirm {
    visibility: hidden;
    margin-left: auto;
    flex: none;
  }
  .row:hover .mini.confirm,
  .mini.confirm:focus-visible {
    visibility: visible;
  }
  .c-dot {
    display: flex;
    justify-content: center;
  }
  .c-art {
    display: flex;
    width: 24px;
    height: 24px;
    border-radius: 3px;
    background: var(--surface-2);
  }
  .head .c-art {
    background: none;
  }
  .c-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 3px;
  }
  .dirty {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warning);
  }
  .c-energy {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--text-muted);
  }
  .ebar {
    width: 22px;
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(90deg, var(--accent) var(--e), var(--surface-3) 0);
  }
  .c-genre.sug .gname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .c-bpm.sug,
  .c-genre.sug,
  .c-key.sug,
  .c-energy.sug {
    display: flex;
    align-items: center;
    gap: 3px;
    color: var(--accent);
    overflow: visible;
  }
  .mini {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    background: none;
    border: 1px solid transparent;
    border-radius: 4px;
    color: var(--text-muted);
    cursor: pointer;
  }
  .mini:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text);
  }
  .mini.ok {
    color: var(--accent);
  }
  .mini:disabled {
    opacity: 0.4;
    cursor: default;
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
