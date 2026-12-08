<!-- Barra da Biblioteca: busca, Filtros, Analisar, Gravar tags e Exibir numa linha só; os filtros
     ligados viram chips e as sugestões prontas viram uma faixa embaixo. Os botões perdem o texto
     quando a área fica estreita (container query), sem nunca quebrar de linha. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte';
  import Popover from '../ui/Popover.svelte';
  import ProgressRing from '../ui/ProgressRing.svelte';
  import FiltersPanel from './FiltersPanel.svelte';
  import { activeCount, bpmBounds, minRating } from '../../filters';
  import { fmt, t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { isBusy, queuedJobs } from '../../stores/jobs.svelte';
  import { layout, resetLayout, toggle } from '../../stores/layout.svelte';
  import {
    acceptSuggestions,
    analyzeBpm,
    cancelAnalysisJob,
    analyzeEnergy,
    analyzeKey,
    AUTO_WRITE_SECONDS,
    bpmPref,
    bpmRanges,
    cancelWrite,
    clearFilters,
    highConfidence,
    highConfidenceGenres,
    highConfidenceKeys,
    lib,
    rejectSuggestions,
    setAutoWrite,
    setFilters,
    setSearch,
    suggestGenres,
    writeTags,
    type BpmRange,
  } from '../../stores/library.svelte';

  let { selectedCount, onfilename }: { selectedCount: number; onfilename: () => void } = $props();

  let bpmRange = $state<BpmRange>('default');

  // ---- Analisar ----
  type Job = { id: 'bpm' | 'key' | 'energy'; label: string; job: { done: number; total: number }; cancel: () => Promise<unknown> };
  const jobs = $derived.by<Job[]>(() => {
    const all: (Job | null)[] = [
      lib.bpmJob ? { id: 'bpm', label: t('tb-analyze-bpm'), job: lib.bpmJob, cancel: () => cancelAnalysisJob('bpm') } : null,
      lib.keyJob ? { id: 'key', label: t('tb-analyze-key'), job: lib.keyJob, cancel: () => cancelAnalysisJob('key') } : null,
      lib.energyJob ? { id: 'energy', label: t('tb-analyze-energy'), job: lib.energyJob, cancel: () => cancelAnalysisJob('energy') } : null,
    ];
    return all.filter((j): j is Job => j !== null);
  });
  const waiting = $derived(queuedJobs().length);
  const busy = $derived(jobs.length > 0 || lib.genreBusy || waiting > 0);
  const running = (id: Job['id']): Job | undefined => jobs.find((j) => j.id === id);
  /** Texto curto do botão durante a análise; a contagem fica no menu e na dica. */
  const runningText = $derived.by(() => {
    if (jobs.length > 1) return t('tb-running-many', { count: jobs.length });
    if (jobs.length === 0 && waiting > 0) return t('tb-queued', { count: waiting });
    return jobs[0]?.label ?? (lib.genreBusy ? t('genre-sug-running') : '');
  });
  /** Andamento geral das análises (0–1); `null` = sem número (sugerir gênero). */
  const overall = $derived.by(() => {
    if (!jobs.length) return null;
    const total = jobs.reduce((n, j) => n + j.job.total, 0);
    return total > 0 ? jobs.reduce((n, j) => n + j.job.done, 0) / total : 0;
  });
  const runningTip = $derived(jobs.map((j) => t('tb-running-one', { what: j.label, done: fmt.number(j.job.done), total: fmt.number(j.job.total) })).join(' · '));

  function runAll(): void {
    // Um de cada vez: os que não cabem agora esperam na fila de processos.
    if (!isBusy('bpm')) void analyzeBpm(bpmRange);
    if (!isBusy('key')) void analyzeKey();
    if (!isBusy('energy')) void analyzeEnergy();
  }

  // ---- Sugestões prontas ----
  const sugg = $derived([
    { id: 'bpm', label: t('tb-analyze-bpm'), list: highConfidence() },
    { id: 'key', label: t('tb-analyze-key'), list: highConfidenceKeys() },
    { id: 'genre', label: t('tb-filters-genre'), list: highConfidenceGenres() },
  ].filter((s) => s.list.length));
  const allSuggIds = (): number[] => sugg.flatMap((s) => s.list.map((x) => x.id));
  /** Todas as sugestões pendentes, também as de baixa confiança que a faixa não lista (deixa a tela limpa). */
  const everySuggIds = (): number[] => [...lib.suggestions, ...lib.keySuggestions, ...lib.energySuggestions, ...lib.genreSuggestions].map((x) => x.id);
  const percent = $derived(Math.round(bpmPref.confidence * 100));

  // ---- Filtros: chips ----
  const fmtBpm = (n: number): string => String(Math.round(n * 100) / 100);
  const bpmLabel = $derived.by(() => {
    const ranges = lib.query.bpm_ranges ?? [];
    const b = bpmBounds(ranges);
    if (b) return b.min == null ? `≤ ${fmtBpm(b.max ?? 0)}` : b.max == null ? `≥ ${fmtBpm(b.min)}` : `${fmtBpm(b.min)}–${fmtBpm(b.max)}`;
    return ranges.map(([a, z]) => `${fmtBpm(Math.min(a, z))}–${fmtBpm(Math.max(a, z))}`).join(', ');
  });
  const genreNames = $derived((lib.query.genres ?? []).map((id) => lib.genres.find((g) => g.id === id)?.name ?? '?'));
  const chips = $derived(
    [
      lib.query.bpm_ranges?.length && { id: 'bpm', text: t('tb-chip-bpm', { range: bpmLabel }), clear: () => setFilters({ bpm_ranges: [] }) },
      lib.query.keys?.length && { id: 'key', text: t('tb-chip-key', { keys: (lib.query.keys ?? []).join(', ') }), clear: () => setFilters({ keys: [] }) },
      lib.query.energy && { id: 'energy', text: t('tb-chip-energy', { min: Math.min(...lib.query.energy), max: Math.max(...lib.query.energy) }), clear: () => setFilters({ energy: null }) },
      lib.query.ratings?.length && {
        id: 'rating',
        text: (() => {
          const min = minRating(lib.query.ratings);
          return min ? t('tb-chip-rating', { min }) : t('tb-chip-rating', { min: Math.min(...(lib.query.ratings ?? [0])) });
        })(),
        clear: () => setFilters({ ratings: [] }),
      },
      lib.query.genres?.length && {
        id: 'genre',
        text: genreNames.length === 1 ? t('tb-chip-genre', { name: genreNames[0] ?? '' }) : t('tb-chip-genres', { count: genreNames.length }),
        clear: () => setFilters({ genres: [] }),
      },
    ].filter((c): c is { id: string; text: string; clear: () => void } => !!c),
  );
  const filterCount = $derived(activeCount(lib.query));

  const pct = $derived(lib.writeProgress ? (lib.writeProgress.done / Math.max(1, lib.writeProgress.total)) * 100 : 0);
</script>

<div class="tbw">
  <div class="toolbar">
    <label class="search">
      <Icon name="search" />
      <input
        type="search"
        aria-label={t('tb-search-label')}
        value={lib.query.search}
        placeholder={t('lib-search-placeholder')}
        oninput={(e) => setSearch(e.currentTarget.value)}
      />
    </label>

    <Popover label={t('tb-filters-title')} minWidth={352}>
      {#snippet trigger({ open, toggle: tg })}
        <button class="tb" class:on={filterCount > 0} aria-haspopup="dialog" aria-expanded={open} title={t('tb-filters')} aria-label={t('tb-filters')} onclick={tg}>
          <Icon name="filter" />
          <span class="lbl">{t('tb-filters')}</span>
          {#if filterCount}<span class="badge num">{filterCount}</span>{/if}
        </button>
      {/snippet}
      <FiltersPanel />
    </Popover>

    <Popover label={t('tb-analyze')} minWidth={300}>
      {#snippet trigger({ open, toggle: tg })}
        <button class="tb" class:busy aria-haspopup="menu" aria-expanded={open} data-tour="bpm" title={busy ? runningTip || runningText : t('tb-analyze')} aria-label={t('tb-analyze')} onclick={tg}>
          {#if busy}<ProgressRing value={overall} size={22} />{:else}<Icon name="sparkle" />{/if}
          <span class="lbl">{busy ? runningText : t('tb-analyze')}</span>
          <Icon name="down" size={13} />
        </button>
      {/snippet}
      {#snippet children(close)}
        <div class="menu" role="menu">
          <button class="mi" role="menuitem" onclick={() => { close(); runAll(); }}>
            <Icon name="sparkle" size={14} />
            <span>{t('tb-analyze-all')}<small>{t('tb-analyze-all-hint')}</small></span>
          </button>
          <div class="sep" role="separator"></div>
          {#each [
            { id: 'bpm' as const, icon: 'waveform' as const, label: t('tb-analyze-bpm'), run: () => analyzeBpm(bpmRange) },
            { id: 'key' as const, icon: 'music' as const, label: t('tb-analyze-key'), run: () => analyzeKey() },
            { id: 'energy' as const, icon: 'bolt' as const, label: t('tb-analyze-energy'), run: () => analyzeEnergy() },
          ] as it (it.id)}
            {@const j = running(it.id)}
            {#if j}
              <button class="mi" role="menuitem" onclick={() => { close(); void j.cancel(); }}>
                <Icon name="x" size={14} />
                <span>{t('tb-analyze-cancel', { what: it.label })}<small class="num">{fmt.number(j.job.done)}/{fmt.number(j.job.total)}</small></span>
              </button>
            {:else if isBusy(it.id)}
              <button class="mi" role="menuitem" disabled>
                <Icon name={it.icon} size={14} />
                <span>{it.label}<small>{t('tb-analyze-queued')}</small></span>
              </button>
            {:else}
              <button class="mi" role="menuitem" onclick={() => { close(); void it.run(); }}>
                <Icon name={it.icon} size={14} />
                <span>{it.label}</span>
              </button>
            {/if}
            {#if it.id === 'bpm' && !lib.bpmJob && !isBusy('bpm')}
              <div class="ranges" role="radiogroup" aria-label={t('tb-analyze-bpm-range')}>
                {#each Object.keys(bpmRanges) as r (r)}
                  <button class="rng" role="radio" aria-checked={bpmRange === r} onclick={() => (bpmRange = r as BpmRange)}>{t(`bpm-range-${r}`)}</button>
                {/each}
              </div>
            {/if}
          {/each}
          <div class="sep" role="separator"></div>
          <button class="mi" role="menuitem" disabled={lib.genreBusy} onclick={() => { close(); void suggestGenres(); }}>
            <Icon name="tag" size={14} />
            <span>{lib.genreBusy ? t('genre-sug-running') : t('tb-analyze-genre')}</span>
          </button>
        </div>
      {/snippet}
    </Popover>

    <span class="grow"></span>

    {#if lib.writing}
      <span
        class="writing"
        role="status"
        aria-live="polite"
        title={lib.writeProgress ? `${t('tags-progress', { done: fmt.number(lib.writeProgress.done), total: fmt.number(lib.writeProgress.total) })}${lib.writeProgress.failed ? ` · ${t('tags-progress-failed', { count: lib.writeProgress.failed })}` : ''}` : t('tags-writing')}
      >
        <ProgressRing value={lib.writeProgress ? pct / 100 : null} size={26} />
        {#if lib.writeProgress?.failed}<em class="bad">{lib.writeProgress.failed}</em>{/if}
      </span>
      <button class="tb" title={t('tags-cancel')} aria-label={t('tags-cancel')} onclick={cancelWrite}>
        <Icon name="x" /><span class="lbl">{t('tags-cancel')}</span>
      </button>
    {:else}
      <span class="split" class:hot={lib.pending > 0}>
        <button class="tb main" class:hot={lib.pending > 0} disabled={lib.pending === 0} title={t('tags-write', { count: lib.pending })} aria-label={t('tags-write', { count: lib.pending })} onclick={() => writeTags()}>
          <Icon name="check" />
          <span class="lbl">{t('tb-write-short')}</span>
          <span class="badge num" class:zero={lib.pending === 0}>{fmt.number(lib.pending)}</span>
        </button>
        <Popover label={t('tb-write-options')} align="right" minWidth={290}>
          {#snippet trigger({ open, toggle: tg })}
            <button class="tb side" class:hot={lib.pending > 0} aria-haspopup="menu" aria-expanded={open} title={t('tb-write-options')} aria-label={t('tb-write-options')} onclick={tg}>
              <Icon name="down" size={13} />
            </button>
          {/snippet}
          {#snippet children(close)}
            <div class="menu" role="menu">
              <button class="mi" role="menuitemcheckbox" aria-checked={lib.autoWrite} onclick={() => setAutoWrite(!lib.autoWrite)}>
                <span class="chk" class:on={lib.autoWrite}>{#if lib.autoWrite}<Icon name="check" size={11} stroke={3} />{/if}</span>
                <span>{t('tags-auto')}<small>{t('tags-auto-hint', { seconds: AUTO_WRITE_SECONDS })}</small></span>
              </button>
              <button class="mi" role="menuitem" disabled={selectedCount === 0} onclick={() => { close(); onfilename(); }}>
                <Icon name="file" size={14} />
                <span>{t('filename-open')}…{#if selectedCount}<small>{t('lib-selected', { count: selectedCount })}</small>{/if}</span>
              </button>
            </div>
          {/snippet}
        </Popover>
      </span>
    {/if}

    <Popover label={t('tb-view')} align="right" minWidth={210}>
      {#snippet trigger({ open, toggle: tg })}
        <button class="tb" aria-haspopup="menu" aria-expanded={open} title={t('layout-views')} aria-label={t('tb-view')} onclick={tg}>
          <Icon name="panelLeft" />
          <span class="lbl">{t('tb-view')}</span>
        </button>
      {/snippet}
      {#snippet children(close)}
        <div class="menu" role="menu">
          {#each [
            { k: 'sidebar' as const, label: t('tb-view-sidebar') },
            { k: 'wave' as const, label: t('tb-view-wave') },
            { k: 'inspector' as const, label: t('tb-view-inspector') },
          ] as v (v.k)}
            <button class="mi" role="menuitemcheckbox" aria-checked={layout.show[v.k]} onclick={() => toggle(v.k)}>
              <span class="chk" class:on={layout.show[v.k]}>{#if layout.show[v.k]}<Icon name="check" size={11} stroke={3} />{/if}</span>
              <span>{v.label}</span>
            </button>
          {/each}
          <div class="sep" role="separator"></div>
          <button class="mi" role="menuitem" onclick={() => { close(); resetLayout(); }}>
            <Icon name="reset" size={14} />
            <span>{t('layout-reset')}</span>
          </button>
        </div>
      {/snippet}
    </Popover>
  </div>

  {#if chips.length}
    <div class="strip chips" aria-label={t('tb-filters-title')}>
      {#each chips as c (c.id)}
        <span class="chip">
          {c.text}
          <button aria-label={t('tb-chip-remove', { label: c.text })} onclick={c.clear}><Icon name="x" size={11} /></button>
        </span>
      {/each}
      {#if chips.length > 1}<button class="link" onclick={clearFilters}>{t('tb-filters-clear')}</button>{/if}
    </div>
  {/if}

  {#if sugg.length}
    <div class="strip sugg" role="status">
      <Icon name="sparkle" size={14} />
      <span class="what">{t('tb-sugg-ready')}</span>
      {#each sugg as s (s.id)}
        <button class="chip pick" title={t('tb-sugg-accept-one', { what: s.label, percent })} onclick={() => acceptSuggestions(s.list.map((x) => x.id))}>
          {t('tb-sugg-chip', { what: s.label, count: fmt.number(s.list.length) })}
        </button>
      {/each}
      <span class="grow"></span>
      <span class="acceptsplit">
        <button class="accept" onclick={() => acceptSuggestions(allSuggIds())}>{t('tb-sugg-accept-all', { percent })}</button>
        <Popover label={t('tb-sugg-more')} align="right" minWidth={190}>
          {#snippet trigger({ open, toggle: tg })}
            <button class="accept side" aria-haspopup="menu" aria-expanded={open} title={t('tb-sugg-more')} aria-label={t('tb-sugg-more')} onclick={tg}>
              <Icon name="down" size={13} />
            </button>
          {/snippet}
          {#snippet children(close)}
            <div class="menu" role="menu">
              <button class="mi" role="menuitem" onclick={() => { close(); void rejectSuggestions(everySuggIds()); }}>
                <Icon name="x" size={14} />
                <span>{t('tb-sugg-reject-all', { count: fmt.number(everySuggIds().length) })}</span>
              </button>
            </div>
          {/snippet}
        </Popover>
      </span>
    </div>
  {/if}
</div>

<style>
  .tbw {
    container-type: inline-size;
    min-width: 0;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    min-width: 0;
  }
  .grow {
    flex: 1 1 0;
    min-width: 0;
  }
  /* A busca nunca fica menor que isto: o resto cede (some o texto dos botões antes). */
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1 1 220px;
    max-width: 420px;
    min-width: 150px;
    height: 30px;
    padding: 0 10px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-dim);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    color: var(--text);
    font: 12px var(--font-mono);
    user-select: text;
  }
  .tb {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    flex: none;
    height: 30px;
    padding: 0 10px;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font: inherit;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
  }
  .tb:hover:not(:disabled),
  .tb[aria-expanded='true'] {
    background: var(--surface-3);
    color: var(--text);
  }
  .tb:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .tb.on {
    color: var(--accent);
  }
  .tb.busy {
    border-color: var(--accent);
    color: var(--text);
  }
  .badge {
    min-width: 17px;
    height: 17px;
    padding: 0 5px;
    display: inline-grid;
    place-items: center;
    background: var(--accent);
    color: var(--accent-contrast);
    border-radius: 9px;
    font-size: 11px;
    font-weight: 700;
  }
  .badge.zero {
    background: var(--surface-3);
    color: var(--text-dim);
  }
  /* Gravar tags: botão dividido; laranja quando há pendências. */
  .split {
    display: inline-flex;
    flex: none;
  }
  .split :global(.pop) {
    display: inline-flex;
  }
  .tb.main {
    border-color: var(--border);
    border-radius: var(--radius-md) 0 0 var(--radius-md);
    color: var(--text);
  }
  .tb.side {
    padding: 0 7px;
    border-color: var(--border);
    border-left-width: 0;
    border-radius: 0 var(--radius-md) var(--radius-md) 0;
  }
  .tb.hot {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-contrast);
  }
  .tb.hot:hover:not(:disabled),
  .tb.hot[aria-expanded='true'] {
    background: var(--accent);
    color: var(--accent-contrast);
    filter: brightness(1.1);
  }
  .tb.hot .badge {
    background: var(--accent-contrast);
    color: var(--accent);
  }
  .tb.side.hot {
    border-left: 1px solid var(--accent-contrast);
  }
  .writing {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .bad {
    margin-left: 6px;
    font-style: normal;
    color: var(--danger);
  }
  /* Menus (dentro do Popover) */
  .menu {
    min-width: 0;
  }
  .mi {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 7px 10px;
    background: none;
    border: 0;
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .mi:hover:not(:disabled) {
    background: var(--surface-3);
  }
  .mi:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .mi :global(svg) {
    flex: none;
    color: var(--text-muted);
  }
  .mi small {
    display: block;
    color: var(--text-muted);
    font-size: 11.5px;
    font-weight: 400;
  }
  .sep {
    height: 1px;
    margin: 5px 4px;
    background: var(--border);
  }
  .ranges {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0 6px 6px 34px;
  }
  .rng {
    padding: 4px 8px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }
  .rng[aria-checked='true'] {
    border-color: var(--accent);
    color: var(--accent);
  }
  .chk {
    display: grid;
    place-items: center;
    flex: none;
    width: 15px;
    height: 15px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--accent-contrast);
  }
  .chk.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .mi .chk :global(svg) {
    color: var(--accent-contrast);
  }
  /* Faixas sob a barra: filtros ligados e sugestões prontas. */
  .strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    margin: 0 12px 6px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 4px 0 10px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 12px;
    color: var(--text);
    font: inherit;
    font-size: 12px;
  }
  .chip button {
    display: grid;
    place-items: center;
    padding: 3px;
    background: none;
    border: 0;
    border-radius: 50%;
    color: var(--text-muted);
    cursor: pointer;
  }
  .chip button:hover {
    color: var(--text);
  }
  .link {
    background: none;
    border: 0;
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .link:hover {
    color: var(--accent);
  }
  .sugg {
    padding: 5px 6px 5px 12px;
    background: var(--surface-1);
    border: 1px solid var(--accent);
    border-radius: var(--radius-lg);
    font-size: 12.5px;
  }
  .sugg > :global(svg) {
    color: var(--accent);
  }
  .sugg .what {
    color: var(--text);
  }
  .chip.pick {
    padding: 0 10px;
    cursor: pointer;
  }
  .chip.pick:hover {
    border-color: var(--accent);
  }
  .accept {
    height: 26px;
    padding: 0 12px;
    background: var(--accent);
    border: 0;
    border-radius: var(--radius-md);
    color: var(--accent-contrast);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .accept:hover {
    filter: brightness(1.1);
  }
  .acceptsplit {
    display: inline-flex;
  }
  .acceptsplit :global(.pop) {
    display: inline-flex;
  }
  .accept:not(.side) {
    border-radius: var(--radius-md) 0 0 var(--radius-md);
  }
  .accept.side {
    display: grid;
    place-items: center;
    padding: 0 6px;
    border-radius: 0 var(--radius-md) var(--radius-md) 0;
    border-left: 1px solid var(--accent-contrast);
  }
  @container (max-width: 700px) {
    .lbl {
      display: none;
    }
    .tb {
      padding: 0 8px;
    }
    .tb.busy .lbl {
      display: inline;
    }
  }
  @container (max-width: 520px) {
    .tb.busy .lbl {
      display: none;
    }
    .search {
      min-width: 130px;
    }
  }
</style>
