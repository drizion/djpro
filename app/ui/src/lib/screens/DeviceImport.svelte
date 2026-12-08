<!-- Importar pendrive do Rekordbox (spec §14.2.9, experimental): escolher o pendrive, ver a prévia
     e importar para a biblioteca. O pendrive só é lido; o que muda é a biblioteca do DJPro. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { fmt, t, tError } from '../i18n';
  import { ipc, isIpcError, type DeviceImportSummary, type ImportDrive } from '../ipc';
  import { go } from '../stores/router.svelte';
  import { experimental, isExperimentalOn, loadExperimental } from '../stores/pendrive.svelte';
  import { toast } from '../stores/toast.svelte';

  type Phase = 'pick' | 'reading' | 'preview' | 'importing' | 'done';

  let drives = $state<ImportDrive[]>([]);
  let selected = $state<string | null>(null);
  let phase = $state<Phase>('pick');
  let summary = $state<DeviceImportSummary | null>(null);
  let overwrite = $state(false);
  let copyNew = $state(false);

  const on = $derived(isExperimentalOn('device_library'));
  const current = $derived(drives.find((d) => d.mount === selected) ?? null);

  const fail = (e: unknown): void => toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
  const label = (d: ImportDrive): string => d.mount.replace(/[\\/]+$/, '');

  async function scan(): Promise<void> {
    try {
      drives = await ipc.deviceImportList();
      if (!drives.some((d) => d.mount === selected)) selected = drives[0]?.mount ?? null;
    } catch (e) {
      fail(e);
    }
  }

  onMount(() => {
    void loadExperimental().then(() => (isExperimentalOn('device_library') ? scan() : undefined));
  });

  async function read(): Promise<void> {
    if (!current) return;
    phase = 'reading';
    try {
      summary = await ipc.deviceImportPreview(current.mount, overwrite);
      phase = 'preview';
    } catch (e) {
      fail(e);
      phase = 'pick';
    }
  }

  async function run(): Promise<void> {
    if (!current) return;
    phase = 'importing';
    try {
      summary = await ipc.deviceImportApply(current.mount, overwrite, copyNew);
      phase = 'done';
    } catch (e) {
      fail(e);
      phase = 'preview';
    }
  }

  const formats = (d: ImportDrive): string =>
    [d.one_library ? t('di-format-one') : null, d.pdb ? t('di-format-pdb') : null].filter((f) => f !== null).join(' + ');
</script>

<AppShell active="integrations">
  <div class="page">
    <div class="title">
      <h1>{t('di-title')}</h1>
      <span class="badge">{t('exp-badge')}</span>
    </div>

    {#if experimental.loaded && !on}
      <p class="muted">{t('di-off')}</p>
      <Button kind="outline" onclick={() => go('settings')}>{t('pd-open-settings')}</Button>
    {:else}
      <p class="muted lead">{t('di-intro')}</p>
      <div class="cols">
        <div class="list">
          <div class="listhead">
            <span class="lbl">{t('di-connected')}</span>
            <button class="link" onclick={scan}>↻ {t('pd-rescan')}</button>
          </div>
          {#each drives as d (d.mount)}
            <button
              class="drive"
              class:on={d.mount === selected}
              disabled={phase === 'reading' || phase === 'importing'}
              onclick={() => {
                selected = d.mount;
                phase = 'pick';
                summary = null;
              }}
            >
              <span class="usb"><Icon name="export" size={20} /></span>
              <span class="info">
                <b>{d.label || label(d)} <span class="mono">{label(d)}</span></b>
                <span class="muted">{fmt.bytes(d.total)} · {d.filesystem} · {t('di-formats', { formats: formats(d) })}</span>
              </span>
            </button>
          {:else}
            <p class="muted">{t('di-none')}</p>
          {/each}
        </div>

        <aside class="side">
          {#if !current}
            <p class="muted">{t('di-pick')}</p>
          {:else if phase === 'pick'}
            <h2>{current.label || label(current)} <span class="mono">{label(current)}</span></h2>
            <p class="muted">{t('di-never-writes')}</p>
            <div class="actions">
              <Button kind="primary" onclick={read}>{t('di-read')}</Button>
            </div>
          {:else if phase === 'reading' || phase === 'importing'}
            <p class="muted">{t('di-reading')}</p>
          {:else if summary}
            <div class="lbl accent">{phase === 'done' ? t('di-done-title') : t('di-summary-title')}</div>
            <h2>{current.label || label(current)} <span class="mono">{label(current)}</span></h2>
            <ul class="nums">
              <li><b>{t('di-tracks', { count: summary.tracks })}</b></li>
              <li>✓ {t('di-existing', { count: summary.existing })}</li>
              {#if phase === 'done' && summary.copied > 0}
                <li>✓ {t('di-copied', { count: summary.copied })}</li>
              {:else}
                <li>
                  • {t('di-new', { count: summary.new })}
                  {#if summary.new > 0 && phase === 'preview'}<span class="hint">{t('di-new-hint', { samples: summary.new_samples.join('; '), size: fmt.bytes(summary.new_bytes) })}</span>{/if}
                </li>
              {/if}
              {#if summary.no_audio > 0}<li>• {t('di-no-audio', { count: summary.no_audio })}</li>{/if}
              <li>✓ {t('di-fields', { fields: summary.fields_changed, count: summary.tracks_changed })}</li>
              <li>✓ {t('di-cues', { count: summary.cues_new })}</li>
              <li>✓ {t('di-grids', { count: summary.grids_new })}</li>
              <li>✓ {t('di-playlists', { count: summary.playlists })}</li>
              {#if summary.with_warnings > 0}<li class="warn">• {t('di-warnings', { count: summary.with_warnings })}</li>{/if}
            </ul>
            {#if phase === 'preview'}
              <label class="ow">
                <input type="checkbox" bind:checked={overwrite} onchange={read} />
                <span>{t('di-overwrite')}<small>{t('di-overwrite-hint')}</small></span>
              </label>
              {#if summary.new > 0}
                <label class="ow">
                  <input type="checkbox" bind:checked={copyNew} />
                  <span>{t('di-copy', { count: summary.new, size: fmt.bytes(summary.new_bytes) })}<small>{t('di-copy-hint')}</small></span>
                </label>
              {/if}
              <p class="muted">{t('di-never-writes')}</p>
              <div class="actions">
                <Button kind="outline" onclick={() => (phase = 'pick')}>{t('di-back')}</Button>
                <Button kind="primary" onclick={run}>{t('di-import')}</Button>
              </div>
            {:else}
              <p>{t('di-done')}</p>
              <div class="actions">
                <Button kind="outline" onclick={() => (phase = 'pick')}>{t('di-back')}</Button>
                <Button kind="primary" onclick={() => go('library')}>{t('di-open-library')}</Button>
              </div>
            {/if}
          {/if}
        </aside>
      </div>
    {/if}
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px 40px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h1 {
    margin: 0;
    font-size: 20px;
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
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .lead {
    max-width: 680px;
    margin: 8px 0 18px;
    line-height: 1.5;
  }
  .mono {
    font: 12px var(--font-mono);
    color: var(--text-dim);
    font-weight: 400;
  }
  .cols {
    display: flex;
    gap: 28px;
    align-items: flex-start;
  }
  .list {
    width: 520px;
    flex: none;
  }
  .listhead {
    display: flex;
    align-items: center;
    margin-bottom: 10px;
  }
  .lbl {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .lbl.accent {
    color: var(--accent);
  }
  .link {
    margin-left: auto;
    padding: 0;
    background: none;
    border: 0;
    color: var(--accent);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .drive {
    display: grid;
    grid-template-columns: 44px 1fr;
    gap: 14px;
    align-items: center;
    width: 100%;
    margin-bottom: 10px;
    padding: 12px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .drive.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 6%, var(--surface-1));
  }
  .usb {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 10px;
    background: var(--surface-2);
    color: var(--text-muted);
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .info b {
    font-size: 14px;
  }
  .side {
    flex: 1;
    min-width: 0;
    padding: 22px 24px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 14px;
  }
  .side h2 {
    margin: 6px 0 2px;
    font-size: 18px;
  }
  .nums {
    margin: 12px 0;
    padding: 0;
    list-style: none;
  }
  .nums li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border);
    font-size: 12.5px;
  }
  .nums li:last-child {
    border-bottom: 0;
  }
  .nums .hint {
    color: var(--text-dim);
  }
  .nums .warn {
    color: var(--warning);
  }
  .ow {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 10px 0;
    font-size: 12.5px;
  }
  .ow small {
    display: block;
    color: var(--text-dim);
    margin-top: 2px;
  }
  .actions {
    display: flex;
    gap: 10px;
    justify-content: flex-end;
    margin-top: 18px;
  }
</style>
