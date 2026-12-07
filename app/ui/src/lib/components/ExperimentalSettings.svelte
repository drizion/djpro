<!-- Ajustes › Recursos experimentais e Chave do pendrive (spec §14.2.8). Tudo nasce desligado; o
     Pendrive DJPro só liga depois do aviso e da confirmação do DJ. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from './ui/Button.svelte';
  import { t, tError } from '../i18n';
  import { open, save } from '@tauri-apps/plugin-dialog';
  import {
    ipc,
    isIpcError,
    type ExperimentalItem,
    type KeyImportPreview,
    type KeyStatus,
    type KnownPendrive,
  } from '../ipc';
  import { experimental, isExperimentalOn, loadExperimental, setExperimental } from '../stores/pendrive.svelte';
  import { toast } from '../stores/toast.svelte';

  const fail = (e: unknown): void => toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');

  onMount(() => {
    void loadExperimental();
  });

  // ---- Aviso antes de ligar ----
  let warning = $state<ExperimentalItem['id'] | null>(null);
  let acknowledged = $state(false);

  async function toggle(item: ExperimentalItem): Promise<void> {
    if (!item.available) return;
    if (item.enabled) {
      try {
        await setExperimental(item.id, false);
      } catch (e) {
        fail(e);
      }
      return;
    }
    acknowledged = false;
    warning = item.id;
  }

  async function confirmWarning(): Promise<void> {
    if (!warning || !acknowledged) return;
    const id = warning;
    warning = null;
    try {
      await setExperimental(id, true);
    } catch (e) {
      fail(e);
    }
  }

  // ---- Chave do pendrive ----
  const pendriveOn = $derived(isExperimentalOn('pendrive'));
  let status = $state<KeyStatus | null>(null);
  let exported = $state<string | null>(null);
  let importText = $state('');
  let preview = $state<KeyImportPreview | null>(null);

  let known = $state<KnownPendrive[]>([]);

  const knownInfo = (p: KnownPendrive): string =>
    [
      t('pd-key-known-info', { prepared: p.prepared }),
      p.tracks === null ? null : t('pd-key-known-tracks', { count: p.tracks }),
    ]
      .filter((s) => s !== null)
      .join(' · ');

  async function refreshKey(): Promise<void> {
    try {
      status = await ipc.pendriveKeyStatus();
      known = await ipc.pendriveKnownList();
    } catch (e) {
      fail(e);
    }
  }

  $effect(() => {
    if (pendriveOn) void refreshKey();
  });

  async function showKey(): Promise<void> {
    try {
      exported = await ipc.pendriveKeyExport();
      await refreshKey();
    } catch (e) {
      fail(e);
    }
  }

  async function saveKeyFile(): Promise<void> {
    try {
      // Garante que a chave existe antes de escolher onde salvar.
      exported ??= await ipc.pendriveKeyExport();
      const path = await save({
        title: t('pd-key-save-title'),
        defaultPath: 'djpro-chave.txt',
        filters: [{ name: 'DJPro', extensions: ['txt'] }],
      });
      if (typeof path !== 'string') return;
      await ipc.pendriveKeySaveFile(path);
      toast(t('pd-key-saved'));
      await refreshKey();
    } catch (e) {
      fail(e);
    }
  }

  async function pickKeyFile(): Promise<void> {
    try {
      const path = await open({
        multiple: false,
        title: t('pd-key-pick-title'),
        filters: [{ name: 'DJPro', extensions: ['txt'] }],
      });
      if (typeof path !== 'string') return;
      importText = await ipc.pendriveKeyReadFile(path);
      await startImport();
    } catch (e) {
      fail(e);
    }
  }

  async function copyKey(): Promise<void> {
    if (!exported) return;
    await navigator.clipboard.writeText(exported);
    toast(t('pd-key-copied'));
  }

  async function startImport(): Promise<void> {
    try {
      preview = await ipc.pendriveKeyImportPreview(importText);
      // Sem chave atual (ou a mesma), não há o que confirmar: importa direto.
      if (!preview.replaces) await doImport(false);
    } catch (e) {
      preview = null;
      fail(e);
    }
  }

  async function doImport(replace: boolean): Promise<void> {
    try {
      status = await ipc.pendriveKeyImport(importText, replace);
      importText = '';
      preview = null;
      exported = null;
      known = await ipc.pendriveKnownList();
      toast(t('pd-key-imported'));
    } catch (e) {
      fail(e);
    }
  }
</script>

<h2>{t('exp-title')}</h2>
<p class="muted">{t('exp-intro')}</p>
<p class="beta">{t('exp-beta')}</p>

{#each experimental.items as item (item.id)}
  <div class="exp" class:soon={!item.available}>
    <div class="body">
      <div class="head">
        <b>{t(`exp-${item.id}-name`)}</b>
        <span class="badge">{t('exp-badge')}</span>
      </div>
      <p class="muted">{t(`exp-${item.id}-desc`)}</p>
      {#if item.id === 'pendrive'}<p class="muted where">{t('exp-pendrive-where')}</p>{/if}
    </div>
    {#if item.available}
      <button
        class="switch"
        class:on={item.enabled}
        role="switch"
        aria-checked={item.enabled}
        aria-label={t(`exp-${item.id}-name`)}
        onclick={() => toggle(item)}
      >
        <i></i><span>{item.enabled ? t('exp-on') : t('exp-off')}</span>
      </button>
    {:else}
      <span class="muted">{t('exp-soon')}</span>
    {/if}
  </div>
{/each}

<div class="means">
  <b>{t('exp-means-title')}</b>
  <ul>
    {#each [1, 2, 3, 4, 5] as n (n)}<li>{t(`exp-means-${n}`)}</li>{/each}
  </ul>
</div>

{#if pendriveOn}
  <h2>{t('pd-key-title')} <span class="badge">{t('exp-badge')}</span></h2>
  <p class="muted">{t('pd-key-intro')}</p>
  <div class="keystate">
    {#if status?.fingerprint}
      <b>{t('pd-key-has')}</b>
      <span class="muted">{t('pd-key-created', { date: status.created ?? '—', fingerprint: status.fingerprint })}</span>
      <span class="muted">{t('pd-key-count', { count: status.pendrives })}</span>
    {:else}
      <b>{t('pd-key-none')}</b>
      <span class="muted">{t('pd-key-none-hint')}</span>
    {/if}
  </div>

  <div class="two">
    <section class="panel">
      <h3>{t('pd-key-export-title')}</h3>
      <p class="muted">{t('pd-key-export-hint')}</p>
      {#if exported}
        <code class="keytext">{exported}</code>
      {/if}
      <div class="actions">
        {#if exported}
          <Button kind="outline" onclick={copyKey}>{t('pd-key-copy')}</Button>
        {:else}
          <Button kind="outline" onclick={showKey}>{t('pd-key-export-show')}</Button>
        {/if}
        <Button kind="outline" onclick={saveKeyFile}>{t('pd-key-save-file')}</Button>
      </div>
      <p class="note">{t('pd-key-password')}</p>
    </section>

    <section class="panel">
      <h3>{t('pd-key-import-title')}</h3>
      <p class="muted">{t('pd-key-import-hint')}</p>
      <textarea rows="3" bind:value={importText} placeholder={t('pd-key-import-placeholder')}></textarea>
      <div class="actions">
        <Button kind="primary" disabled={!importText.trim()} onclick={startImport}>{t('pd-key-import-button')}</Button>
        <Button kind="outline" onclick={pickKeyFile}>{t('pd-key-pick-file')}</Button>
      </div>
      <p class="note danger">{t('pd-key-import-replaces')}</p>
    </section>
  </div>

  {#if status?.fingerprint}
    <h2>{t('pd-key-known-title')}</h2>
    <p class="muted">{t('pd-key-known-hint')}</p>
    {#if known.length === 0}
      <p class="muted">{t('pd-key-known-empty')}</p>
    {:else}
      <ul class="known">
        {#each known as p (p.id)}
          <li>
            <b>{p.label}</b>
            <span class="muted">{knownInfo(p)}</span>
            <span class="state" class:ok={p.verified}>
              {p.verified ? t('pd-key-known-valid') : t('pd-key-known-offline')}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
{/if}

{#if warning}
  <div class="backdrop" role="presentation">
    <div class="dialog" role="dialog" aria-modal="true" aria-label={t('pd-warn-title')}>
      <header>
        <h2>{t('pd-warn-title')}</h2>
        <span class="badge">{t('exp-badge')}</span>
      </header>
      <p class="muted">{t('pd-warn-intro')}</p>
      <h3>{t('pd-warn-does-title')}</h3>
      <p>{t('pd-warn-does')}</p>
      <h3>{t('pd-warn-never-title')}</h3>
      <p>{t('pd-warn-never')}</p>
      <h3>{t('pd-warn-risk-title')}</h3>
      <p>{t('pd-warn-risk')}</p>
      <label class="ack"><input type="checkbox" bind:checked={acknowledged} /> {t('pd-warn-ack')}</label>
      <footer>
        <Button kind="outline" onclick={() => (warning = null)}>{t('pd-warn-cancel')}</Button>
        <Button kind="primary" disabled={!acknowledged} onclick={confirmWarning}>{t('pd-warn-confirm')}</Button>
      </footer>
    </div>
  </div>
{/if}

{#if preview?.replaces}
  <div class="backdrop" role="presentation">
    <div class="dialog narrow" role="dialog" aria-modal="true" aria-label={t('pd-key-confirm-title')}>
      <header><h2>{t('pd-key-confirm-title')}</h2></header>
      <p class="muted">{t('pd-key-import-replaces')}</p>
      <dl>
        <dt>{t('pd-key-confirm-current')}</dt>
        <dd class="num">{preview.current}</dd>
        <dt>{t('pd-key-confirm-incoming')}</dt>
        <dd class="num">{preview.incoming}</dd>
      </dl>
      <footer>
        <Button kind="outline" onclick={() => (preview = null)}>{t('pd-warn-cancel')}</Button>
        <Button kind="primary" onclick={() => doImport(true)}>{t('pd-key-confirm-yes')}</Button>
      </footer>
    </div>
  </div>
{/if}

<style>
  h2 {
    margin: 22px 0 10px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  h3 {
    margin: 14px 0 4px;
    font-size: 11.5px;
    color: var(--text-muted);
  }
  p {
    margin: 4px 0;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .muted {
    color: var(--text-muted);
  }
  .beta {
    padding: 10px 14px;
    border: 1px solid color-mix(in srgb, var(--warning) 50%, transparent);
    border-radius: 8px;
    background: color-mix(in srgb, var(--warning) 8%, transparent);
    color: var(--text-muted);
  }
  .badge {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 8px;
    border: 1px solid color-mix(in srgb, var(--warning) 50%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--warning) 14%, transparent);
    color: var(--warning);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.6px;
    text-transform: uppercase;
  }
  .exp {
    display: flex;
    align-items: flex-start;
    gap: 16px;
    margin-top: 10px;
    padding: 14px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .exp.soon {
    opacity: 0.6;
  }
  .exp .body {
    flex: 1;
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13.5px;
  }
  .where {
    color: var(--accent);
  }
  .switch {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 12px 0 4px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .switch i {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--text-dim);
  }
  .switch.on {
    border-color: var(--accent);
    color: var(--text);
  }
  .switch.on i {
    background: var(--accent);
  }
  .means {
    margin-top: 14px;
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 12.5px;
    color: var(--text-muted);
  }
  .means ul {
    margin: 6px 0 0;
    padding-left: 18px;
    line-height: 1.7;
  }
  .keystate {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 10px 0;
    padding: 12px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 12.5px;
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
  .panel {
    padding: 14px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .panel h3 {
    margin-top: 0;
    font-size: 10.5px;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .keytext {
    display: block;
    margin: 8px 0;
    padding: 8px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
    font: 11px var(--font-mono);
    color: var(--text-muted);
    word-break: break-all;
  }
  textarea {
    display: block;
    width: 100%;
    margin: 8px 0;
    padding: 8px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: 11px var(--font-mono);
    resize: vertical;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 8px 0 0;
  }
  .known {
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-1);
  }
  .known li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    font-size: 12.5px;
  }
  .known li + li {
    border-top: 1px solid var(--border);
  }
  .known .muted {
    flex: 1;
  }
  .state {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .state.ok {
    color: var(--success);
  }
  .note {
    margin-top: 12px;
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--warning) 40%, transparent);
    border-radius: 8px;
    background: color-mix(in srgb, var(--warning) 8%, transparent);
    color: var(--text-muted);
  }
  .note.danger {
    border-color: color-mix(in srgb, var(--danger) 40%, transparent);
    background: color-mix(in srgb, var(--danger) 7%, transparent);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.6);
    z-index: 40;
  }
  .dialog {
    width: 620px;
    max-width: 94vw;
    max-height: 88vh;
    overflow-y: auto;
    padding: 20px 24px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.6);
  }
  .dialog.narrow {
    width: 460px;
  }
  .dialog header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .dialog header h2 {
    margin: 0;
    font-size: 17px;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text);
  }
  .dialog footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 18px;
  }
  .ack {
    display: flex;
    gap: 8px;
    margin-top: 16px;
    font-size: 12.5px;
    cursor: pointer;
  }
  .ack input {
    accent-color: var(--accent);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 14px;
    margin: 12px 0 0;
    font-size: 12.5px;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    font-weight: 600;
  }
</style>
