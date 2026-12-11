<!-- Pacote portátil (spec §7.10): criar um .djpropack para trocar de computador e abrir um pacote
     numa biblioteca nova. A tela diz sempre, em texto, se as músicas estão ou não incluídas. -->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { open, save } from '@tauri-apps/plugin-dialog';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { fmt, t, tError } from '../i18n';
  import {
    ipc,
    isIpcError,
    onPackageEvents,
    type PackageDone,
    type PackageEstimate,
    type PackageHeader,
    type PackageVariant,
  } from '../ipc';
  import { refreshSidebar, reload } from '../stores/library.svelte';
  import { toast } from '../stores/toast.svelte';

  /** Limite de arquivo do FAT32. */
  const FOUR_GIB = 4 * 1024 ** 3;

  let variant = $state<PackageVariant>('analyses');
  let estimate = $state<PackageEstimate | null>(null);
  let running = $state<'export' | 'import' | null>(null);
  let progress = $state<{ done: number; total: number; stage: string } | null>(null);
  let result = $state<PackageDone | null>(null);
  let packFile = $state<string | null>(null);
  let header = $state<PackageHeader | null>(null);
  let musicDir = $state('');
  let overwrite = $state(false);
  let off: (() => void) | undefined;

  const fail = (e: unknown): void => toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
  const pct = $derived(progress && progress.total ? Math.round((progress.done / progress.total) * 100) : 0);
  const tooBig = $derived(variant === 'full' && !!estimate && estimate.audio_bytes > FOUR_GIB);
  const hasMusic = $derived(header?.variant === 'full');

  onMount(async () => {
    off = await onPackageEvents({
      progress: (p) => (progress = { done: p.done, total: p.total ?? 0, stage: p.stage_key }),
      done: async (d) => {
        running = null;
        progress = null;
        result = d;
        if (d.kind === 'imported') await Promise.all([reload(), refreshSidebar()]);
      },
      failed: (e) => {
        running = null;
        progress = null;
        fail(e);
      },
    });
    void ipc.packageEstimate().then((e) => (estimate = e)).catch(() => {});
  });
  onDestroy(() => off?.());

  async function exportPack(): Promise<void> {
    const output = await save({
      defaultPath: variant === 'full' ? 'biblioteca-completa.djpropack' : 'biblioteca-leve.djpropack',
      filters: [{ name: 'DJPro', extensions: ['djpropack'] }],
    });
    if (!output) return;
    result = null;
    running = 'export';
    progress = { done: 0, total: 0, stage: 'package-stage-audio' };
    try {
      await ipc.packageExportStart(output, variant === 'full');
    } catch (e) {
      running = null;
      progress = null;
      fail(e);
    }
  }

  async function choosePack(): Promise<void> {
    const file = await open({ multiple: false, filters: [{ name: 'DJPro', extensions: ['djpropack'] }] });
    if (typeof file !== 'string') return;
    try {
      header = await ipc.packageInspect(file);
      packFile = file;
      result = null;
    } catch (e) {
      header = null;
      packFile = null;
      fail(e);
    }
  }

  async function chooseFolder(): Promise<void> {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === 'string') musicDir = dir;
  }

  async function importPack(): Promise<void> {
    if (!packFile || !musicDir) return;
    result = null;
    running = 'import';
    progress = { done: 0, total: 0, stage: 'package-stage-extract' };
    try {
      await ipc.packageImportStart(packFile, musicDir, overwrite);
    } catch (e) {
      running = null;
      progress = null;
      fail(e);
    }
  }
</script>

<section class="card main import">
  <header>
    <Icon name="export" size={20} />
    <h2>{t('pkg-title')}</h2>
  </header>
  <p class="muted">{t('pkg-explain')}</p>
  <div class="cols">
    <div>
      <h3>{t('pkg-export')}</h3>
      <label class="opt">
        <input type="radio" name="pkg-variant" value="analyses" bind:group={variant} disabled={!!running} />
        <span>
          <b>{t('pkg-variant-light')}</b>
          <span class="muted small">{t('pkg-variant-light-hint')}</span>
        </span>
      </label>
      <label class="opt">
        <input type="radio" name="pkg-variant" value="full" bind:group={variant} disabled={!!running} />
        <span>
          <b>{t('pkg-variant-full')}</b>
          <span class="muted small">{t('pkg-variant-full-hint')}</span>
        </span>
      </label>
      {#if estimate}
        <p class="muted small">
          {variant === 'full'
            ? t('pkg-estimate-full', { size: fmt.bytes(estimate.audio_bytes), tracks: fmt.number(estimate.tracks) })
            : t('pkg-estimate-light', { tracks: fmt.number(estimate.tracks) })}
        </p>
        {#if estimate.without_signature}
          <p class="muted small warn-text">
            {t(variant === 'full' ? 'pkg-nosig-full' : 'pkg-nosig-light', { count: estimate.without_signature })}
          </p>
        {/if}
      {/if}
      {#if tooBig}<p class="muted small warn-text">{t('pkg-fat32')}</p>{/if}
      <Button kind="outline" icon="export" disabled={!!running} onclick={exportPack}>{t('pkg-export-button')}</Button>
      {#if result?.kind === 'exported'}
        <p class="done">
          <Icon name="check" />
          {result.header.variant === 'full'
            ? t('pkg-exported-full', { files: fmt.number(result.header.audio.length), size: fmt.bytes(result.header.audio.reduce((n, a) => n + a.size, 0)) })
            : t('pkg-exported-light', { tracks: fmt.number(result.header.tracks) })}
        </p>
        {#if result.header.audio_failed.length}
          <p class="muted small warn-text">{t('pkg-unreadable', { count: result.header.audio_failed.length })}</p>
        {/if}
      {/if}
    </div>
    <div>
      <h3>{t('pkg-import')}</h3>
      <p class="muted small">{t('pkg-import-hint')}</p>
      <Button kind="outline" icon="folder" disabled={!!running} onclick={choosePack}>{t('pkg-import-choose')}</Button>
      {#if header}
        <p class="small">{t('pkg-summary', { name: header.workspace_name, tracks: fmt.number(header.tracks), playlists: header.playlists })}</p>
        <p class="small {hasMusic ? 'ok' : 'warn-text'}">
          {hasMusic
            ? t('pkg-has-music', { files: fmt.number(header.audio.length), size: fmt.bytes(header.audio.reduce((n, a) => n + a.size, 0)) })
            : t('pkg-no-music')}
        </p>
        <p class="muted small">{t(hasMusic ? 'pkg-folder-full' : 'pkg-folder-light')}</p>
        <Button kind="outline" icon="folder" disabled={!!running} onclick={chooseFolder}>{t('pkg-folder-choose')}</Button>
        {#if musicDir}<span class="path" title={musicDir}>{musicDir}</span>{/if}
        <label class="over">
          <input type="checkbox" bind:checked={overwrite} disabled={!!running} />
          {t('pkg-overwrite')}
        </label>
        <Button kind="primary" disabled={!!running || !musicDir} onclick={importPack}>{t('pkg-run')}</Button>
      {/if}
      {#if result?.kind === 'imported'}
        <p class="done"><Icon name="check" /> {t('pkg-imported')} {t('pkg-undo')}</p>
        {#if result.written + result.reused > 0}
          <p class="muted small">{t('pkg-imported-music', { written: result.written, reused: result.reused, renamed: result.renamed })}</p>
        {/if}
        <p class="muted small">
          {t('pkg-imported-changes', {
            fields: fmt.number(result.applied.changes.fields),
            cues: fmt.number(result.applied.changes.cues),
            grids: fmt.number(result.applied.changes.beatgrids),
            playlists: result.applied.playlists.created,
          })}
        </p>
        {#if result.applied.unmatched}
          <p class="muted small warn-text">{t('pkg-missing', { count: result.applied.unmatched })}</p>
        {/if}
        {#if result.signature_missing}
          <p class="muted small warn-text">{t('pkg-signature-missing', { count: result.signature_missing })}</p>
        {/if}
      {/if}
    </div>
  </div>
  {#if running && progress}
    <div class="actions">
      <progress max={progress.total || 1} value={progress.done}></progress>
      <span class="muted num">
        {progress.stage === 'package-stage-audio' ? t('pkg-running-audio') : progress.stage === 'package-stage-extract' ? t('pkg-running-extract') : t('pkg-running')}
        {#if progress.total}{progress.done} / {progress.total} · {pct}%{/if}
      </span>
      <Button kind="outline" onclick={() => ipc.packageCancel()}>{t('pkg-cancel')}</Button>
    </div>
  {/if}
</section>

<style>
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 28px;
    margin-top: 14px;
  }
  .opt {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 8px 0;
    font-size: 12.5px;
  }
  .opt input {
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .opt span span {
    display: block;
  }
  .done {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 14px 0 4px;
    color: var(--success);
    font-size: 12.5px;
  }
  .ok {
    color: var(--success);
  }
  .warn-text {
    color: var(--warning);
  }
  .path {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    margin: 6px 0;
    font: 11.5px var(--font-mono);
    color: var(--text-muted);
  }
  .over {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 0 12px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .over input {
    accent-color: var(--accent);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 16px;
  }
  .actions progress {
    flex: 1;
    accent-color: var(--accent);
  }
  .small {
    font-size: 12px;
  }
</style>
