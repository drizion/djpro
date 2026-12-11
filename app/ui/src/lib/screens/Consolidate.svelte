<!-- Consolidar projeto (spec §7.9): junta as músicas de todas as pastas da biblioteca (HD, SSD,
     pendrive) num destino só. Mostra a prévia (faixas, tamanho, espaço livre, disco de cada
     origem, nomes repetidos, ausentes), copia sem sobrescrever e religa as faixas. Os originais
     ficam onde estão e tudo se desfaz com Ctrl+Z. -->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { fmt, t, tError } from '../i18n';
  import {
    ipc,
    isIpcError,
    onConsolidateEvents,
    type ConsolidateDone,
    type ConsolidateLayout,
    type ConsolidatePreview,
  } from '../ipc';
  import { lib, refreshSidebar, reload, undo } from '../stores/library.svelte';
  import { go } from '../stores/router.svelte';
  import { toast } from '../stores/toast.svelte';
  import { workspace } from '../stores/workspace.svelte';

  let destination = $state('');
  let layout = $state<ConsolidateLayout>('per-source');
  let preview = $state<ConsolidatePreview | null>(null);
  let checking = $state(false);
  let running = $state(false);
  let progress = $state<{ done: number; total: number } | null>(null);
  let result = $state<ConsolidateDone | null>(null);
  let off: (() => void) | undefined;
  /** Evita que uma prévia antiga (mais lenta) sobrescreva a mais nova. */
  let ticket = 0;

  const ready = $derived(
    !!preview && !preview.blocked && preview.enough_space && !running && preview.copy + preview.already + preview.reuse > 0,
  );

  function fail(e: unknown): void {
    toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
  }

  async function refresh(): Promise<void> {
    const mine = ++ticket;
    checking = true;
    try {
      const p = await ipc.consolidatePreview(destination, layout);
      if (mine === ticket) preview = p;
    } catch (e) {
      if (mine === ticket) fail(e);
    } finally {
      if (mine === ticket) checking = false;
    }
  }

  onMount(async () => {
    off = await onConsolidateEvents({
      progress: (p) => (progress = { done: p.done, total: p.total ?? 0 }),
      done: async (d) => {
        running = false;
        progress = null;
        result = d;
        if (d.workspace) workspace.current = d.workspace;
        lib.canUndo = d.can_undo;
        await Promise.all([reload(), refreshSidebar()]);
      },
      failed: (e) => {
        running = false;
        progress = null;
        fail(e);
      },
    });
    void refresh();
  });
  onDestroy(() => off?.());

  async function pick(): Promise<void> {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir !== 'string') return;
    destination = dir;
    result = null;
    await refresh();
  }

  async function setLayout(l: ConsolidateLayout): Promise<void> {
    layout = l;
    await refresh();
  }

  async function start(): Promise<void> {
    if (!ready) return;
    running = true;
    result = null;
    progress = { done: 0, total: preview?.copy ?? 0 };
    try {
      await ipc.consolidateStart(destination, layout);
    } catch (e) {
      running = false;
      progress = null;
      fail(e);
    }
  }

  async function undoIt(): Promise<void> {
    await undo();
    result = null;
    await refresh();
  }

  const diskLabel = (d: 'ssd' | 'slow'): string => t(d === 'ssd' ? 'cons-disk-ssd' : 'cons-disk-slow');
  const pct = $derived(progress && progress.total ? Math.round((progress.done / progress.total) * 100) : 0);
  const failedCount = $derived(result?.failed.length ?? 0);
</script>

<AppShell active="library">
  <div class="page">
    <header>
      <button class="back" onclick={() => go('reconnect')}><Icon name="chevron" size={14} /> {t('rc-title')}</button>
      <h1>{t('cons-title')}</h1>
      <p class="muted">{t('cons-explain')}</p>
    </header>

    <section>
      <h2>{t('cons-step-dest')}</h2>
      <div class="dest">
        <code class:empty={!destination}>{destination || t('cons-no-dest')}</code>
        <Button kind={destination ? 'ghost' : 'primary'} icon="folder" disabled={running} onclick={pick}>
          {t(destination ? 'cons-change-dest' : 'cons-pick-dest')}
        </Button>
      </div>
      <p class="muted">{t('cons-dest-hint')}</p>
      <div class="layouts" role="radiogroup" aria-label={t('cons-layout')}>
        <label class:on={layout === 'per-source'}>
          <input type="radio" name="layout" checked={layout === 'per-source'} disabled={running} onchange={() => setLayout('per-source')} />
          <span><strong>{t('cons-layout-per-source')}</strong><small>{t('cons-layout-per-source-hint')}</small></span>
        </label>
        <label class:on={layout === 'flat'}>
          <input type="radio" name="layout" checked={layout === 'flat'} disabled={running} onchange={() => setLayout('flat')} />
          <span><strong>{t('cons-layout-flat')}</strong><small>{t('cons-layout-flat-hint')}</small></span>
        </label>
      </div>
    </section>

    {#if preview}
      <section>
        <h2>{t('cons-step-preview')}</h2>
        {#if preview.blocked && preview.blocked !== 'empty'}
          <p class="alert" role="alert">{t(`cons-blocked-${preview.blocked}`)}</p>
        {/if}

        <div class="sources">
          {#each preview.sources as s (s.id)}
            <div class="source" class:bad={!s.reachable}>
              <code>{s.root}</code>
              <span class="chips">
                <span class="chip" class:ssd={s.disk === 'ssd'}>{diskLabel(s.disk)}</span>
                {#if !s.reachable}<span class="chip warn">{t('rc-not-found')}</span>{/if}
              </span>
              <span class="muted num">
                {t('rc-tracks', { count: s.tracks })} · {fmt.bytes(s.bytes)}{#if s.missing} · <em>{t('rc-missing', { count: s.missing })}</em>{/if}
              </span>
            </div>
          {/each}
        </div>

        {#if destination && !preview.blocked}
          <div class="summary">
            <div><strong class="num">{fmt.number(preview.copy)}</strong><span>{t('cons-sum-copy')}</span></div>
            <div><strong class="num">{fmt.bytes(preview.bytes)}</strong><span>{t('cons-sum-size')}</span></div>
            <div class:warn={!preview.enough_space}>
              <strong class="num">{preview.free === null ? '—' : fmt.bytes(preview.free)}</strong><span>{t('cons-sum-free')}</span>
            </div>
            {#if preview.already}<div><strong class="num">{fmt.number(preview.already)}</strong><span>{t('cons-sum-already')}</span></div>{/if}
            {#if preview.renamed}<div><strong class="num">{fmt.number(preview.renamed)}</strong><span>{t('cons-sum-renamed')}</span></div>{/if}
          </div>
          {#if !preview.enough_space}
            <p class="alert" role="alert">{t('cons-no-space', { need: fmt.bytes(preview.bytes), free: fmt.bytes(preview.free ?? 0) })}</p>
          {/if}
          <p class="muted">
            {t('cons-dest-disk', { disk: diskLabel(preview.dest_disk) })} · {t(preview.parallel ? 'cons-speed-parallel' : 'cons-speed-sequential')}
          </p>

          {#if preview.samples.length}
            <div class="samples">
              {#each preview.samples as s (s.from)}
                <div class="sample" class:renamed={s.renamed}>
                  <span class="name">{s.title}</span>
                  <code class="old">{s.from}</code>
                  <code class="new">{s.to}</code>
                  {#if s.renamed}<span class="chip warn">{t('cons-renamed')}</span>{/if}
                </div>
              {/each}
            </div>
          {/if}
        {/if}

        {#if preview.missing.length}
          <details class="missing" open>
            <summary>{t('cons-missing', { count: preview.missing.length })}</summary>
            <p class="muted">{t('cons-missing-hint')}</p>
            {#each preview.missing.slice(0, 20) as m (m.id)}
              <div class="sample"><span class="name">{m.title}</span><code class="old">{m.from}</code></div>
            {/each}
            {#if preview.missing.length > 20}<p class="muted">{t('cons-more', { count: preview.missing.length - 20 })}</p>{/if}
          </details>
        {/if}
      </section>
    {:else if checking}
      <p class="muted">{t('rc-checking')}</p>
    {/if}

    <section class="actions">
      {#if running && progress}
        <progress max={progress.total || 1} value={progress.done}></progress>
        <span class="muted num">{progress.done} / {progress.total} · {pct}%</span>
        <Button kind="ghost" onclick={() => ipc.consolidateCancel()}>{t('dup-sig-cancel')}</Button>
      {:else}
        <Button kind="primary" disabled={!ready} onclick={start}>
          {t('cons-start', { count: (preview?.copy ?? 0) + (preview?.already ?? 0) + (preview?.reuse ?? 0) })}
        </Button>
        <span class="muted">{t('cons-safe')}</span>
      {/if}
    </section>

    {#if result}
      <section class="result" role="status">
        <h2>{t(result.canceled ? 'cons-done-canceled' : 'cons-done')}</h2>
        <p>
          {t('cons-done-summary', { moved: fmt.number(result.moved), copied: fmt.number(result.copied), size: fmt.bytes(result.bytes) })}
        </p>
        {#if result.released.length}<p class="muted">{t('cons-released', { count: result.released.length })}</p>{/if}
        {#if failedCount}<p class="alert">{t('cons-failed', { count: failedCount })}</p>{/if}
        {#if result.missing.length}<p class="muted">{t('cons-left-missing', { count: result.missing.length })}</p>{/if}
        <p class="muted">{t('cons-originals')}</p>
        <div class="row">
          {#if result.can_undo}<Button kind="outline" onclick={undoIt}>{t('action-undo')}</Button>{/if}
          <Button kind="primary" onclick={() => go('library')}>{t('nav-library')}</Button>
        </div>
      </section>
    {/if}
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px;
    display: grid;
    align-content: start;
    gap: 22px;
  }
  header h1 {
    margin: 6px 0 4px;
    font-size: 18px;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }
  .back :global(svg) {
    transform: rotate(90deg);
  }
  .back:hover {
    color: var(--accent);
  }
  h2 {
    margin: 0 0 8px;
    font-size: 13px;
  }
  .muted {
    margin: 0;
    color: var(--text-muted);
    font-size: 12.5px;
  }
  section {
    display: grid;
    gap: 10px;
  }
  .dest {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .dest code {
    flex: 1;
    overflow-wrap: anywhere;
  }
  .dest code.empty {
    color: var(--text-dim);
  }
  .layouts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 8px;
  }
  .layouts label {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    cursor: pointer;
  }
  .layouts label.on {
    border-color: var(--accent);
  }
  .layouts span {
    display: grid;
    gap: 2px;
    font-size: 12.5px;
  }
  .layouts small {
    color: var(--text-muted);
    font-size: 11.5px;
  }
  .sources {
    display: grid;
    gap: 6px;
  }
  .source {
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: center;
    gap: 6px 14px;
    padding: 8px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .source.bad {
    border-color: color-mix(in srgb, var(--danger) 60%, var(--border));
  }
  .source code {
    overflow-wrap: anywhere;
  }
  .source em {
    color: var(--warning);
    font-style: normal;
  }
  .chips {
    display: flex;
    gap: 4px;
  }
  .chip {
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }
  .chip.ssd {
    color: var(--success);
  }
  .chip.warn {
    color: var(--warning);
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .summary div {
    display: grid;
    gap: 2px;
    min-width: 120px;
    padding: 10px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .summary strong {
    font-size: 16px;
  }
  .summary span {
    color: var(--text-muted);
    font-size: 11.5px;
  }
  .summary .warn {
    border-color: var(--danger);
  }
  .summary .warn strong {
    color: var(--danger);
  }
  .alert {
    margin: 0;
    padding: 8px 12px;
    border: 1px solid color-mix(in srgb, var(--danger) 60%, var(--border));
    border-radius: var(--radius-md);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
    font-size: 12.5px;
  }
  .samples,
  .missing {
    display: grid;
    gap: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .missing {
    padding: 8px 12px;
    background: var(--surface-1);
  }
  .missing summary {
    cursor: pointer;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--warning);
  }
  .sample {
    display: grid;
    grid-template-columns: minmax(120px, 1fr) 2fr 2fr auto;
    align-items: baseline;
    gap: 10px;
    padding: 6px 12px;
    background: var(--surface-1);
    font-size: 12.5px;
  }
  .missing .sample {
    grid-template-columns: minmax(120px, 1fr) 4fr;
    padding: 4px 0;
  }
  .sample code {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 11.5px;
  }
  .old {
    color: var(--text-dim);
  }
  .new {
    color: var(--text-muted);
  }
  .actions {
    grid-auto-flow: column;
    justify-content: start;
    align-items: center;
    gap: 14px;
  }
  .actions progress {
    width: 320px;
  }
  .result {
    padding: 14px 16px;
    background: var(--surface-1);
    border: 1px solid color-mix(in srgb, var(--success) 50%, var(--border));
    border-radius: var(--radius-md);
  }
  .result p {
    margin: 0;
    font-size: 13px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
</style>
