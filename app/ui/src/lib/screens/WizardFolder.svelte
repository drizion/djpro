<!-- Passo 2: escolher pastas de músicas (spec §6.3, protótipo 02). -->
<script lang="ts">
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import DeviceNotice from '../components/DeviceNotice.svelte';
  import Wizard from '../components/Wizard.svelte';
  import { fmt, t } from '../i18n';
  import { go } from '../stores/router.svelte';
  import { startScan } from '../stores/scan.svelte';
  import {
    addSource,
    addSourceFromDialog,
    removeSource,
    sourceAbsolute,
    workspace,
  } from '../stores/workspace.svelte';

  const sources = $derived(workspace.current?.config.sources ?? []);
  const folders = $derived(sources.map((_, i) => sourceAbsolute(i)));
  let dragging = $state(false);

  // Arrastar pasta do sistema: o Tauri entrega caminhos via evento da janela.
  $effect(() => {
    let off: (() => void) | undefined;
    import('@tauri-apps/api/webview').then(async ({ getCurrentWebview }) => {
      off = await getCurrentWebview().onDragDropEvent(async (e) => {
        if (e.payload.type === 'enter' || e.payload.type === 'over') dragging = true;
        else if (e.payload.type === 'leave') dragging = false;
        else if (e.payload.type === 'drop') {
          dragging = false;
          for (const p of e.payload.paths) await addSource(p);
        }
      });
    });
    return () => off?.();
  });
</script>

<Wizard step={1}>
  <h1>{t('folder-title')}</h1>
  <p class="sub">{t('folder-subtitle')}</p>

  <div class="drop" class:dragging>
    <svg class="illu" viewBox="0 0 600 150" aria-hidden="true">
      <path
        class="big"
        d="M230 30a8 8 0 0 1 8-8h40l12 12h72a8 8 0 0 1 8 8v70a8 8 0 0 1-8 8H238a8 8 0 0 1-8-8z"
      />
      <path class="small" d="M256 56a4 4 0 0 1 4-4h20l6 6h30a4 4 0 0 1 4 4v28a4 4 0 0 1-4 4h-56a4 4 0 0 1-4-4z" />
      <path class="small" d="M292 70a4 4 0 0 1 4-4h20l6 6h30a4 4 0 0 1 4 4v28a4 4 0 0 1-4 4h-56a4 4 0 0 1-4-4z" />
      <g class="sparks">
        <circle cx="208" cy="54" r="3" /><circle cx="196" cy="82" r="2" />
        <circle cx="398" cy="48" r="2.5" /><circle cx="410" cy="90" r="3" />
      </g>
    </svg>
    <strong>{t('folder-drop')}</strong>
    <Button kind="primary" icon="folder" onclick={addSourceFromDialog}>{t('folder-choose')}</Button>
  </div>

  {#if sources.length}
    <section class="list">
      <h2>{t('folder-selected')}</h2>
      {#each sources as src, i (src.path)}
        {@const abs = sourceAbsolute(i)}
        {@const prev = workspace.previews[abs]}
        <div class="row">
          <span class="ico"><Icon name="folder" /></span>
          <span class="path num">{abs}</span>
          <span class="count">
            {#if prev}{t('folder-audio-files', { count: prev.audio_files })}{:else if prev === null}{t(
                'folder-counting',
              )}{/if}
          </span>
          <span class="size num">{prev ? fmt.bytes(prev.bytes) : ''}</span>
          <button class="remove" title={t('folder-remove')} onclick={() => removeSource(i)}>
            <Icon name="x" />
          </button>
        </div>
      {/each}
      <button class="add" onclick={addSourceFromDialog}>{t('folder-add-another')}</button>
    </section>
  {/if}

  <DeviceNotice {folders} />

  {#if workspace.error}<p class="error" role="alert">{workspace.error}</p>{/if}

  <footer>
    <Button kind="ghost" onclick={() => go('home')}>{t('action-back')}</Button>
    <Button kind="primary" icon="search" disabled={!sources.length} onclick={startScan}>
      {t('folder-scan', { count: sources.length })}
    </Button>
  </footer>
</Wizard>

<style>
  h1 {
    margin: 48px 0 8px;
    font-size: 26px;
  }
  .sub {
    margin: 0 0 32px;
    color: var(--text-muted);
    font-size: 14px;
  }
  .drop {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    width: 600px;
    padding: 16px 0 28px;
    background: var(--surface-1);
    border: 1.5px dashed var(--accent);
    border-radius: 12px;
    transition: background 120ms;
  }
  .drop.dragging {
    background: var(--surface-2);
  }
  .drop strong {
    font-size: 16px;
  }
  .illu {
    width: 600px;
    height: 150px;
  }
  .illu .big {
    fill: var(--surface-3);
    stroke: var(--text-muted);
    stroke-width: 2;
  }
  .illu .small {
    fill: var(--surface-2);
    stroke: var(--text-dim);
    stroke-width: 1.5;
  }
  .sparks {
    fill: var(--accent);
  }
  .list {
    width: 600px;
    margin-top: 28px;
  }
  h2 {
    margin: 0 0 10px;
    font-size: 11px;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .row {
    display: grid;
    grid-template-columns: 24px 1fr auto 70px 24px;
    align-items: center;
    gap: 10px;
    height: 44px;
    padding: 0 12px;
    margin-bottom: 8px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  .ico {
    color: var(--accent);
    display: flex;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--text-muted);
    font-size: 12px;
  }
  .size {
    color: var(--text-dim);
    font-size: 12px;
    text-align: right;
  }
  .remove,
  .add {
    background: none;
    border: 0;
    cursor: pointer;
    padding: 0;
  }
  .remove {
    color: var(--text-dim);
    display: flex;
  }
  .remove:hover {
    color: var(--danger);
  }
  .add {
    color: var(--accent);
    font-weight: 500;
    margin-top: 4px;
  }
  .error {
    color: var(--danger);
  }
  footer {
    display: flex;
    justify-content: space-between;
    width: 600px;
    margin: auto 0 48px;
    padding-top: 32px;
  }
</style>
