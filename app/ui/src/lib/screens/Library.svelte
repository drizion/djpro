<!-- Biblioteca (spec §10, protótipo 04). o painel de waveform fica sob a tabela. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import FilenameDialog from '../components/library/FilenameDialog.svelte';
  import GenresDialog from '../components/library/GenresDialog.svelte';
  import HistoryDialog from '../components/library/HistoryDialog.svelte';
  import Inspector from '../components/library/Inspector.svelte';
  import Sidebar from '../components/library/Sidebar.svelte';
  import TrackTable from '../components/library/TrackTable.svelte';
  import WaveformPanel from '../components/library/WaveformPanel.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { fmt, t } from '../i18n';
  import { ipc, onBpmEvents } from '../ipc';
  import type { TrackRow } from '../ipc';
  import {
    acceptSuggestions,
    analyzeBpm,
    applyEdits,
    AUTO_WRITE_SECONDS,
    bpmRanges,
    highConfidence,
    onBpmDone,
    onBpmProgress,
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
    writeTags,
  } from '../stores/library.svelte';

  let table = $state<ReturnType<typeof TrackTable>>();
  let historyRow = $state<TrackRow | null>(null);
  let filenameOpen = $state(false);
  let genresOpen = $state(false);
  const selectedCount = $derived(Object.keys(lib.selected).length);
  const single = $derived(selectedCount === 1 ? selectedRows()[0] : undefined);

  let bpmRange = $state<BpmRange>('default');

  onMount(() => {
    void initLibrary();
    let off: (() => void) | undefined;
    void onBpmEvents({
      progress: (p) => onBpmProgress(p.done, p.total ?? 0),
      done: (d) => void onBpmDone(d.analyzed, d.failed),
      failed: () => void onBpmDone(0, 0),
    }).then((u) => (off = u));
    return () => off?.();
  });

  function inField(e: KeyboardEvent): boolean {
    const el = e.target as HTMLElement | null;
    return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable);
  }

  /** Atalhos da biblioteca (spec §10.2). Dentro de campos de texto, o navegador cuida. */
  function onkeydown(e: KeyboardEvent): void {
    const mod = e.ctrlKey || e.metaKey;
    if (inField(e) || historyRow || filenameOpen || genresOpen) return;
    if (mod && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      void (e.shiftKey ? redo() : undo());
    } else if (mod && e.key.toLowerCase() === 'y') {
      e.preventDefault();
      void redo();
    } else if (mod && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      selectAllLoaded();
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
  <div class="layout">
    <Sidebar onmanage={() => (genresOpen = true)} />
    <section class="main">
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
        <div class="bpm">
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
              {t('bpm-accept-all', { count: highConfidence().length })}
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
          <Button kind="outline" icon="check" disabled={lib.pending === 0 || lib.writing} onclick={() => writeTags()}>
            {t(lib.writing ? 'tags-writing' : 'tags-write', { count: lib.pending })}
          </Button>
        </div>
        <span class="count">
          {#if selectedCount}{t('lib-selected', { count: selectedCount })} · {/if}
          {t('lib-count', { shown: fmt.number(lib.total), total: fmt.number(lib.stats?.total ?? lib.total) })}
        </span>
      </div>
      <TrackTable bind:this={table} />
      <WaveformPanel row={single} />
    </section>
    <Inspector onhistory={(row) => (historyRow = row)} />
  </div>

  {#snippet status()}
    {#if lib.stats}
      <span>{t('home-tracks', { count: lib.stats.total })} · {fmt.bytes(lib.stats.total_bytes)}</span>
    {/if}
  {/snippet}
</AppShell>

{#if genresOpen}
  <GenresDialog onclose={() => (genresOpen = false)} />
{/if}

{#if filenameOpen}
  <FilenameDialog ids={Object.keys(lib.selected).map(Number)} onclose={() => (filenameOpen = false)} />
{/if}

{#if historyRow}
  <HistoryDialog row={historyRow} onclose={() => (historyRow = null)} />
{/if}

<style>
  .layout {
    display: grid;
    grid-template-columns: 216px 1fr 316px;
    height: 100%;
  }
  .main {
    display: grid;
    grid-template-rows: 50px 1fr auto;
    min-width: 0;
    min-height: 0;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 420px;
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
  .write {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-left: auto;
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
