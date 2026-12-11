<!-- Ajustes › Recursos experimentais (`part="features"`) e Chave do pendrive (`part="key"`) (spec §14.2.8). Tudo nasce desligado; o
     Pendrive DJPro só liga depois do aviso e da confirmação do DJ. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from './ui/Button.svelte';
  import Icon from './ui/Icon.svelte';
  import Card from './settings/Card.svelte';
  import Toggle from './settings/Toggle.svelte';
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

  let { part }: { part: 'features' | 'key' } = $props();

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

{#if part === 'features'}
  <div class="grid">
    <div class="col">
      <p class="beta"><Icon name="alert" size={18} /><span>{t('exp-beta')}</span></p>

      {#each experimental.items as item (item.id)}
        <div class:soon={!item.available}>
          <Card title={t(`exp-${item.id}-name`)} badge={t('exp-badge')} hint={t(`exp-${item.id}-desc`)}>
            {#snippet actions()}
              {#if item.available}
                <span class="state">{item.enabled ? t('exp-on') : t('exp-off')}</span>
                <Toggle checked={item.enabled} label={t(`exp-${item.id}-name`)} onchange={() => toggle(item)} />
              {:else}
                <span class="state">{t('exp-soon')}</span>
              {/if}
            {/snippet}
            {#if item.id === 'pendrive'}<p class="where">{t('exp-pendrive-where')}</p>{/if}
            {#if item.id === 'pendrive_phrases'}<p class="where">{t('exp-pendrive_phrases-where')}</p>{/if}
            {#if item.id === 'device_library'}<p class="where">{t('exp-device_library-where')}</p>{/if}
          </Card>
        </div>
      {/each}
    </div>

    <aside>
      <h2 class="sub">{t('exp-means-title')}</h2>
      <Card>
        <ul class="means">
          {#each [1, 2, 3, 4, 5] as n (n)}<li>{t(`exp-means-${n}`)}</li>{/each}
        </ul>
      </Card>
    </aside>
  </div>
{:else if pendriveOn}
  <div class="col key">
    <Card title={t('pd-key-title')} badge={t('exp-badge')}>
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
    </Card>

    <div class="two">
      <Card title={t('pd-key-export-title')} hint={t('pd-key-export-hint')}>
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
      </Card>

      <Card title={t('pd-key-import-title')} hint={t('pd-key-import-hint')}>
        <textarea rows="3" bind:value={importText} placeholder={t('pd-key-import-placeholder')} aria-label={t('pd-key-import-title')}></textarea>
        <div class="actions">
          <Button kind="primary" disabled={!importText.trim()} onclick={startImport}>{t('pd-key-import-button')}</Button>
          <Button kind="outline" onclick={pickKeyFile}>{t('pd-key-pick-file')}</Button>
        </div>
        <p class="note danger">{t('pd-key-import-replaces')}</p>
      </Card>
    </div>

    {#if status?.fingerprint}
      <Card title={t('pd-key-known-title')} hint={t('pd-key-known-hint')}>
        {#if known.length === 0}
          <p class="muted">{t('pd-key-known-empty')}</p>
        {:else}
          <ul class="known">
            {#each known as p (p.id)}
              <li>
                <b>{p.label}</b>
                <span class="muted">{knownInfo(p)}</span>
                <span class="kstate" class:ok={p.verified}>
                  {p.verified ? t('pd-key-known-valid') : t('pd-key-known-offline')}
                </span>
              </li>
            {/each}
          </ul>
        {/if}
      </Card>
    {/if}
  </div>
{/if}

{#if part === 'features' && warning}
  {@const w = warning === 'device_library' ? 'dl-warn' : warning === 'pendrive_phrases' ? 'ph-warn' : 'pd-warn'}
  <div class="backdrop" role="presentation">
    <div class="dialog" role="dialog" aria-modal="true" aria-label={t(`${w}-title`)}>
      <header>
        <h2>{t(`${w}-title`)}</h2>
        <span class="badge">{t('exp-badge')}</span>
      </header>
      <p class="muted">{t(`${w}-intro`)}</p>
      <h3>{t(`${w}-does-title`)}</h3>
      <p>{t(`${w}-does`)}</p>
      <h3>{t(`${w}-never-title`)}</h3>
      <p>{t(`${w}-never`)}</p>
      <h3>{t(`${w}-risk-title`)}</h3>
      <p>{t(`${w}-risk`)}</p>
      <label class="ack"><input type="checkbox" bind:checked={acknowledged} /> {t(`${w}-ack`)}</label>
      <footer>
        <Button kind="outline" onclick={() => (warning = null)}>{t('pd-warn-cancel')}</Button>
        <Button kind="primary" disabled={!acknowledged} onclick={confirmWarning}>{t('pd-warn-confirm')}</Button>
      </footer>
    </div>
  </div>
{/if}

{#if part === 'key' && preview?.replaces}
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
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    gap: 28px;
    align-items: start;
  }
  @media (max-width: 1100px) {
    .grid,
    .two {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .beta {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin: 0;
    padding: 14px 16px;
    border: 1px solid color-mix(in srgb, var(--warning) 45%, transparent);
    border-radius: 10px;
    background: color-mix(in srgb, var(--warning) 8%, transparent);
    color: var(--text-muted);
  }
  .beta :global(svg) {
    flex: none;
    margin-top: 1px;
    color: var(--warning);
  }
  .soon {
    opacity: 0.6;
  }
  .state {
    color: var(--text-dim);
    font-size: 12.5px;
  }
  .where {
    margin: 0;
    color: var(--accent);
  }
  .sub {
    margin: 0 0 12px;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text);
  }
  .means {
    margin: 0;
    padding-left: 18px;
    color: var(--text-muted);
    font-size: 12.5px;
    line-height: 1.6;
  }
  .means li {
    margin-bottom: 10px;
  }
  .keystate {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    align-items: start;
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
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .known li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    font-size: 12.5px;
  }
  .known li + li {
    border-top: 1px solid var(--border);
  }
  .known .muted {
    flex: 1;
  }
  .kstate {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .kstate.ok {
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
