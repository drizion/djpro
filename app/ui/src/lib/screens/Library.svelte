<!-- Biblioteca (spec §10, protótipo 04). o painel de waveform fica sob a tabela. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { maybeStartTour } from '../stores/tour.svelte';
  import { dialogs } from '../stores/dialogs.svelte';
  import { toggleReview } from '../menus';
  import AppShell from '../components/AppShell.svelte';
  import FilenameDialog from '../components/library/FilenameDialog.svelte';
  import GenresDialog from '../components/library/GenresDialog.svelte';
  import HistoryDialog from '../components/library/HistoryDialog.svelte';
  import SimilarDialog from '../components/library/SimilarDialog.svelte';
  import Inspector from '../components/library/Inspector.svelte';
  import Sidebar from '../components/library/Sidebar.svelte';
  import TrackTable from '../components/library/TrackTable.svelte';
  import WaveformPanel from '../components/library/WaveformPanel.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import Splitter from '../components/ui/Splitter.svelte';
  import { fmt, t } from '../i18n';
  import { ipc, onArtworkDone, onBpmEvents, onEnergyEvents, onKeyEvents, type SourceStatus } from '../ipc';
  import { go } from '../stores/router.svelte';
  import { maybeAutoAnalyze } from '../stores/analysis.svelte';
  import type { TrackRow } from '../ipc';
  import {
    DIVIDER,
    LIMITS,
    fit,
    layout,
    maxWidth,
    resetLayout,
    setWaveDetail,
    setWidth,
    toggle,
  } from '../stores/layout.svelte';
  import {
    acceptSuggestions,
    analyzeBpm,
    analyzeEnergy,
    analyzeKey,
    applyEdits,
    AUTO_WRITE_SECONDS,
    bpmRanges,
    bpmPref,
    highConfidence,
    highConfidenceGenres,
    highConfidenceKeys,
    suggestGenres,
    onArtworkRead,
    onBpmDone,
    onBpmProgress,
    onEnergyDone,
    onEnergyProgress,
    onKeyDone,
    onKeyProgress,
    type BpmRange,
    initLibrary,
    lib,
    redo,
    rowAt,
    select,
    selectAllLoaded,
    selectedRows,
    setSearch,
    setAutoWrite,
    undo,
    cancelWrite,
    writeTags,
  } from '../stores/library.svelte';

  let table = $state<ReturnType<typeof TrackTable>>();
  let filenameOpen = $state(false);
  const selectedCount = $derived(Object.keys(lib.selected).length);
  const single = $derived(selectedCount === 1 ? selectedRows()[0] : undefined);

  let bpmRange = $state<BpmRange>('default');
  /** Largura do contêiner dos painéis; os limites dos painéis dependem dela. */
  let total = $state(1280);
  $effect(() => fit(total));

  /** Pastas da área de trabalho: as que não existem neste computador pedem reconexão (§5.3). */
  let sources = $state<SourceStatus[]>([]);
  const unreachable = $derived(sources.filter((s) => !s.reachable).length);
  const missingFiles = $derived(sources.reduce((n, s) => n + s.missing, 0));

  onMount(() => {
    void initLibrary();
    maybeStartTour();
    void maybeAutoAnalyze();
    void ipc
      .relocateSources()
      .then((s) => (sources = s))
      .catch(() => {});
    let off: (() => void) | undefined;
    void onBpmEvents({
      progress: (p) => onBpmProgress(p.done, p.total ?? 0),
      done: (d) => void onBpmDone(d.analyzed, d.failed),
      failed: () => void onBpmDone(0, 0),
    }).then((u) => (off = u));
    let offKey: (() => void) | undefined;
    void onKeyEvents({
      progress: (p) => onKeyProgress(p.done, p.total ?? 0),
      done: (d) => void onKeyDone(d.analyzed, d.failed),
      failed: () => void onKeyDone(0, 0),
    }).then((u) => (offKey = u));
    let offEnergy: (() => void) | undefined;
    void onEnergyEvents({
      progress: (p) => onEnergyProgress(p.done, p.total ?? 0),
      done: (d) => void onEnergyDone(d.analyzed, d.failed, d.action),
      failed: () => void onEnergyDone(0, 0, null),
    }).then((u) => (offEnergy = u));
    let offArt: (() => void) | undefined;
    void onArtworkDone((d) => onArtworkRead(d.found)).then((u) => (offArt = u));
    return () => {
      off?.();
      offKey?.();
      offEnergy?.();
      offArt?.();
    };
  });

  function inField(e: KeyboardEvent): boolean {
    const el = e.target as HTMLElement | null;
    return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable);
  }

  /** Atalhos da biblioteca (spec §10.2). Dentro de campos de texto, o navegador cuida. */
  function onkeydown(e: KeyboardEvent): void {
    const mod = e.ctrlKey || e.metaKey;
    if (inField(e) || dialogs.history || filenameOpen || dialogs.genres || dialogs.similar) return;
    if (mod && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      void (e.shiftKey ? redo() : undo());
    } else if (mod && e.key.toLowerCase() === 'y') {
      e.preventDefault();
      void redo();
    } else if (mod && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      selectAllLoaded();
    } else if (mod && e.altKey && e.code === 'KeyH' && single) {
      e.preventDefault();
      dialogs.history = single;
    } else if (!mod && !e.altKey && e.key.toLowerCase() === 'x' && selectedCount) {
      e.preventDefault();
      void toggleReview(selectedRows());
    } else if (!mod && /^[0-5]$/.test(e.key) && selectedCount) {
      void applyEdits([{ field: 'rating', value: e.key }]);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const cur = lib.anchor ?? -1;
      const next = Math.max(0, Math.min(lib.total - 1, cur + (e.key === 'ArrowDown' ? 1 : -1)));
      if (rowAt(next)) {
        select(next, { range: e.shiftKey });
        if (!e.shiftKey) lib.anchor = next;
        table?.reveal(next);
      }
    }
  }
</script>

<svelte:window {onkeydown} />

<AppShell active="library">
  <div class="layout" bind:clientWidth={total}>
    {#if layout.show.sidebar}
      <div class="side" style:width="{layout.sidebar}px">
        <Sidebar onmanage={() => (dialogs.genres = true)} />
      </div>
      <Splitter
        orientation="vertical"
        label={t('layout-resize-sidebar')}
        value={layout.sidebar}
        min={LIMITS.sidebar.min}
        max={maxWidth('sidebar', total)}
        onchange={(v) => setWidth('sidebar', v, total)}
        onreset={() => setWidth('sidebar', LIMITS.sidebar.def, total)}
      />
    {/if}
    <section class="main">
      {#if unreachable || (lib.query.view === 'missing' && missingFiles)}
        <div class="reconnect" role="status">
          <Icon name="alert" />
          <span>{unreachable ? t('rc-banner', { count: unreachable }) : t('rc-banner-missing', { count: missingFiles })}</span>
          <Button kind="outline" icon="folder" onclick={() => go('reconnect')}>{t('rc-title')}</Button>
        </div>
      {/if}
      <div class="toolbar">
        <label class="search">
          <Icon name="search" />
          <input
            type="search"
            value={lib.query.search}
            placeholder={t('lib-search-placeholder')}
            oninput={(e) => setSearch(e.currentTarget.value)}
          />
        </label>
        <div class="bpm" data-tour="bpm">
          {#if lib.bpmJob}
            <span class="muted num">{t('bpm-running', lib.bpmJob)}</span>
            <Button kind="ghost" onclick={() => ipc.bpmCancel()}>{t('dup-sig-cancel')}</Button>
          {:else}
            <select bind:value={bpmRange} aria-label={t('bpm-range')} title={t('bpm-range')}>
              {#each Object.keys(bpmRanges) as r (r)}<option value={r}>{t(`bpm-range-${r}`)}</option>{/each}
            </select>
            <Button kind="ghost" icon="waveform" onclick={() => analyzeBpm(bpmRange)}>{t('bpm-analyze')}</Button>
          {/if}
          {#if highConfidence().length}
            <Button kind="outline" icon="sparkle" onclick={() => acceptSuggestions(highConfidence().map((s) => s.id))}>
              {t('bpm-accept-all', { count: highConfidence().length, percent: Math.round(bpmPref.confidence * 100) })}
            </Button>
          {/if}
          {#if lib.keyJob}
            <span class="muted num">{t('key-running', lib.keyJob)}</span>
            <Button kind="ghost" onclick={() => ipc.keyCancel()}>{t('dup-sig-cancel')}</Button>
          {:else}
            <Button kind="ghost" icon="music" onclick={() => analyzeKey()}>{t('key-analyze')}</Button>
          {/if}
          {#if lib.energyJob}
            <span class="muted num">{t('energy-running', lib.energyJob)}</span>
            <Button kind="ghost" onclick={() => ipc.energyCancel()}>{t('dup-sig-cancel')}</Button>
          {:else}
            <Button kind="ghost" icon="sparkle" onclick={() => analyzeEnergy()}>{t('energy-analyze')}</Button>
          {/if}
          <Button kind="ghost" icon="sparkle" disabled={lib.genreBusy} onclick={() => suggestGenres()}>
            {lib.genreBusy ? t('genre-sug-running') : t('genre-sug-run')}
          </Button>
          {#if highConfidenceGenres().length}
            <Button kind="outline" icon="sparkle" onclick={() => acceptSuggestions(highConfidenceGenres().map((s) => s.id))}>
              {t('genre-sug-accept-all', { count: highConfidenceGenres().length, percent: Math.round(bpmPref.confidence * 100) })}
            </Button>
          {/if}
          {#if highConfidenceKeys().length}
            <Button kind="outline" icon="sparkle" onclick={() => acceptSuggestions(highConfidenceKeys().map((s) => s.id))}>
              {t('key-accept-all', { count: highConfidenceKeys().length, percent: Math.round(bpmPref.confidence * 100) })}
            </Button>
          {/if}
        </div>
        <div class="write">
          <Button kind="ghost" icon="file" disabled={selectedCount === 0} onclick={() => (filenameOpen = true)}>
            {t('filename-open')}
          </Button>
          <label class="auto" title={t('tags-auto-hint', { seconds: AUTO_WRITE_SECONDS })}>
            <input type="checkbox" checked={lib.autoWrite} onchange={(e) => setAutoWrite(e.currentTarget.checked)} />
            {t('tags-auto')}
          </label>
          {#if lib.writing}
            <div class="progress" role="status" aria-live="polite">
              <div class="bar"><i style:width="{lib.writeProgress ? (lib.writeProgress.done / Math.max(1, lib.writeProgress.total)) * 100 : 0}%"></i></div>
              <span class="num">
                {#if lib.writeProgress}
                  {t('tags-progress', { done: fmt.number(lib.writeProgress.done), total: fmt.number(lib.writeProgress.total) })}
                  {#if lib.writeProgress.failed}<em class="bad">{t('tags-progress-failed', { count: lib.writeProgress.failed })}</em>{/if}
                {:else}{t('tags-writing')}{/if}
              </span>
              {#if lib.writeProgress}<span class="file" title={lib.writeProgress.file}>{lib.writeProgress.file}</span>{/if}
            </div>
            <Button kind="ghost" icon="x" onclick={cancelWrite}>{t('tags-cancel')}</Button>
          {:else}
            <Button kind="outline" icon="check" disabled={lib.pending === 0} onclick={() => writeTags()}>
              {t('tags-write', { count: lib.pending })}
            </Button>
          {/if}
        </div>
        <span class="views" role="group" aria-label={t('layout-views')}>
          <button class="vt" class:on={layout.show.sidebar} aria-pressed={layout.show.sidebar} title={t('layout-toggle-sidebar')} aria-label={t('layout-toggle-sidebar')} onclick={() => toggle('sidebar')}><Icon name="panelLeft" /></button>
          <button class="vt" class:on={layout.show.wave} aria-pressed={layout.show.wave} title={t('layout-toggle-wave')} aria-label={t('layout-toggle-wave')} onclick={() => toggle('wave')}><Icon name="panelBottom" /></button>
          <button class="vt" class:on={layout.show.inspector} aria-pressed={layout.show.inspector} title={t('layout-toggle-inspector')} aria-label={t('layout-toggle-inspector')} onclick={() => toggle('inspector')}><Icon name="panelRight" /></button>
          <button class="vt" title={t('layout-reset')} aria-label={t('layout-reset')} onclick={resetLayout}><Icon name="reset" /></button>
        </span>
        <span class="count">
          {#if selectedCount}{t('lib-selected', { count: selectedCount })} · {/if}
          {t('lib-count', { shown: fmt.number(lib.total), total: fmt.number(lib.stats?.total ?? lib.total) })}
        </span>
      </div>
      <TrackTable bind:this={table} />
      {#if layout.show.wave}
        <Splitter
          orientation="horizontal"
          label={t('layout-resize-wave')}
          value={layout.waveDetail}
          min={LIMITS.waveDetail.min}
          max={LIMITS.waveDetail.max}
          invert
          onchange={setWaveDetail}
          onreset={() => setWaveDetail(LIMITS.waveDetail.def)}
        />
        <WaveformPanel row={single} />
      {/if}
    </section>
    {#if layout.show.inspector}
      <Splitter
        orientation="vertical"
        label={t('layout-resize-inspector')}
        value={layout.inspector}
        min={LIMITS.inspector.min}
        max={maxWidth('inspector', total)}
        invert
        onchange={(v) => setWidth('inspector', v, total)}
        onreset={() => setWidth('inspector', LIMITS.inspector.def, total)}
      />
      <div class="insp" style:width="{layout.inspector}px">
        <Inspector onhistory={(row) => (dialogs.history = row)} />
      </div>
    {/if}
  </div>

  {#snippet status()}
    {#if lib.stats}
      <span>{t('home-tracks', { count: lib.stats.total })} · {fmt.bytes(lib.stats.total_bytes)}</span>
    {/if}
  {/snippet}
</AppShell>

{#if dialogs.genres}
  <GenresDialog onclose={() => (dialogs.genres = false)} />
{/if}

{#if filenameOpen}
  <FilenameDialog ids={Object.keys(lib.selected).map(Number)} onclose={() => (filenameOpen = false)} />
{/if}

{#if dialogs.history}
  <HistoryDialog row={dialogs.history} onclose={() => (dialogs.history = null)} />
{/if}

{#if dialogs.similar}
  <SimilarDialog rows={dialogs.similar} onclose={() => (dialogs.similar = null)} />
{/if}

<style>
  .layout {
    display: flex;
    height: 100%;
    min-width: 0;
    overflow: hidden;
  }
  .side,
  .insp {
    flex: none;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .main {
    flex: 1 1 0;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .main > :global(.table) {
    flex: 1 1 0;
  }
  .reconnect {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 8px 12px 0;
    padding: 6px 6px 6px 12px;
    background: color-mix(in srgb, var(--warning) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--warning) 45%, var(--border));
    border-radius: var(--radius-md);
    font-size: 12.5px;
  }
  .reconnect > span {
    flex: 1;
  }
  .reconnect :global(svg) {
    color: var(--warning);
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    padding: 8px 12px;
  }
  .views {
    display: flex;
    gap: 2px;
  }
  .vt {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    background: none;
    border: 0;
    border-radius: var(--radius-md);
    color: var(--text-dim);
    cursor: pointer;
  }
  .vt:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  .vt.on {
    color: var(--accent);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1 1 160px;
    max-width: 420px;
    min-width: 0;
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
    background: none;
    border: 0;
    outline: none;
    color: var(--text);
    font: 12px var(--font-mono);
    user-select: text;
  }
  .write :global(button) {
    white-space: nowrap;
  }
  .bpm {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
  .bpm select {
    height: 28px;
    padding: 0 6px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
  }
  .bpm :global(button) {
    white-space: nowrap;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12px;
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 180px;
    max-width: 260px;
    font-size: 11.5px;
    color: var(--text-muted);
  }
  .progress .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .progress .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.15s linear;
  }
  .progress .file {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text-dim);
    font-size: 10.5px;
  }
  .progress .bad {
    margin-left: 6px;
    font-style: normal;
    color: var(--danger);
  }
  .write {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
  }
  .auto {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }
  .auto input {
    accent-color: var(--accent);
  }
  .count {
    color: var(--text-muted);
    font-size: 12px;
  }
</style>
