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
  import ReviewClearDialog from '../components/library/ReviewClearDialog.svelte';
  import SimilarDialog from '../components/library/SimilarDialog.svelte';
  import Inspector from '../components/library/Inspector.svelte';
  import LibraryToolbar from '../components/library/LibraryToolbar.svelte';
  import Sidebar from '../components/library/Sidebar.svelte';
  import TrackTable from '../components/library/TrackTable.svelte';
  import WaveformPanel from '../components/library/WaveformPanel.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import Splitter from '../components/ui/Splitter.svelte';
  import { fmt, t, tError } from '../i18n';
  import { ipc, isIpcError, onArtworkDone, type SourceStatus } from '../ipc';
  import { startScan } from '../stores/scan.svelte';
  import { toast } from '../stores/toast.svelte';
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
    applyEdits,
    clearSelection,
    onArtworkRead,
    refreshSidebar,
    reload,
    initLibrary,
    lib,
    redo,
    rowAt,
    select,
    selectAllLoaded,
    selectedRows,
    setSearch,
    undo,
  } from '../stores/library.svelte';

  let table = $state<ReturnType<typeof TrackTable>>();
  let filenameOpen = $state(false);
  let clearOpen = $state(false);
  const selectedCount = $derived(Object.keys(lib.selected).length);

  /** Tira as faixas selecionadas da lista de ausentes (não apaga nada; desfaz com Ctrl+Z). */
  async function dismissSelected(): Promise<void> {
    const ids = Object.keys(lib.selected).map(Number);
    if (!ids.length) return;
    try {
      const res = await ipc.missingDismiss(ids, true);
      lib.canUndo = res.can_undo;
      lib.canRedo = res.can_redo;
      clearSelection();
      toast(t('rc-dismissed', { count: ids.length }), 'info', { label: t('action-undo'), run: undo });
      await Promise.all([reload(), refreshSidebar()]);
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }
  const single = $derived(selectedCount === 1 ? selectedRows()[0] : undefined);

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
    let offArt: (() => void) | undefined;
    void onArtworkDone((d) => onArtworkRead(d.found)).then((u) => (offArt = u));
    return () => {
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
    if (inField(e) || dialogs.history || filenameOpen || clearOpen || dialogs.genres || dialogs.similar) return;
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
      {#if unreachable}
        <div class="reconnect" role="status">
          <Icon name="alert" />
          <span>{t('rc-banner', { count: unreachable })}</span>
          <Button kind="outline" icon="folder" onclick={() => go('reconnect')}>{t('rc-title')}</Button>
        </div>
      {/if}
      {#if lib.query.view === 'missing' && missingFiles}
        <div class="reconnect" role="status">
          <Icon name="alert" />
          <span>{t('rc-missing-view', { count: missingFiles })}</span>
          <Button kind="outline" icon="search" onclick={startScan}>{t('rc-rescan')}</Button>
          <Button kind="outline" icon="trash" disabled={!selectedCount} title={t('rc-dismiss-hint')} onclick={dismissSelected}>
            {t('rc-dismiss', { count: selectedCount })}
          </Button>
          <Button kind="outline" icon="folder" onclick={() => go('reconnect')}>{t('rc-title')}</Button>
        </div>
      {/if}
      {#if lib.query.view === 'review' && lib.total}
        <div class="reconnect" role="status">
          <Icon name="trash" />
          <span>{t('review-banner', { count: lib.total })}</span>
          <Button kind="outline" icon="trash" title={t('review-clear-hint')} onclick={() => (clearOpen = true)}>
            {t('review-clear')}
          </Button>
        </div>
      {/if}
      <LibraryToolbar {selectedCount} onfilename={() => (filenameOpen = true)} />
      <TrackTable bind:this={table} />
      <div class="listfoot num" role="status">
        {#if selectedCount}{t('lib-selected', { count: selectedCount })} · {/if}
        {t('lib-count', { shown: fmt.number(lib.total), total: fmt.number(lib.stats?.total ?? lib.total) })}
      </div>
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

{#if clearOpen}
  <ReviewClearDialog count={lib.total} onclose={() => (clearOpen = false)} />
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
  .listfoot {
    padding: 4px 12px;
    border-top: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 12px;
  }
</style>
