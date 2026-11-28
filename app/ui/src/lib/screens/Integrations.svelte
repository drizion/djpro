<!-- Integrações (spec §14): Rekordbox via rekordbox.xml; os demais softwares aparecem como
     "Em breve". O assistente mostra onde clicar no Rekordbox para importar o XML. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { save } from '@tauri-apps/plugin-dialog';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { t, tError } from '../i18n';
  import { ipc, isIpcError, type IntegrationDto, type RekordboxReport } from '../ipc';
  import { exp } from '../stores/export.svelte';
  import { toast } from '../stores/toast.svelte';

  let list = $state<IntegrationDto[]>([]);
  let pointTo = $state<'library' | 'copies'>('library');
  let busy = $state(false);
  let report = $state<RekordboxReport | null>(null);

  onMount(() => {
    void ipc.integrationsList().then((l) => (list = l)).catch(() => {});
  });

  const hasDestination = $derived(exp.destination.trim() !== '');

  async function generate(): Promise<void> {
    const output = await save({
      defaultPath: 'rekordbox.xml',
      filters: [{ name: 'Rekordbox XML', extensions: ['xml'] }],
    });
    if (!output) return;
    busy = true;
    report = null;
    try {
      report = await ipc.rekordboxExport(
        $state.snapshot(exp.config),
        pointTo === 'copies' ? exp.destination : null,
        output,
      );
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    } finally {
      busy = false;
    }
  }

  const steps = ['int-rb-step-1', 'int-rb-step-2', 'int-rb-step-3', 'int-rb-step-4'];
</script>

<AppShell active="integrations">
  <div class="page">
    <h1>{t('nav-integrations')}</h1>

    <section class="card main">
      <header>
        <Icon name="plug" size={20} />
        <h2>Rekordbox</h2>
        <span class="ok">{t('int-available')}</span>
      </header>
      <p class="muted">{t('int-rb-explain')}</p>

      <div class="cols">
        <div>
          <h3>{t('int-rb-generate')}</h3>
          <label class="opt">
            <input type="radio" bind:group={pointTo} value="library" />
            <span><strong>{t('int-rb-point-library')}</strong><em>{t('int-rb-point-library-hint')}</em></span>
          </label>
          <label class="opt" class:off={!hasDestination}>
            <input type="radio" bind:group={pointTo} value="copies" disabled={!hasDestination} />
            <span>
              <strong>{t('int-rb-point-copies')}</strong>
              <em>{hasDestination ? exp.destination : t('int-rb-point-copies-none')}</em>
            </span>
          </label>
          <p class="muted small">{t('int-rb-playlists-hint')}</p>
          <Button kind="primary" icon="export" disabled={busy} onclick={generate}>{t('int-rb-button')}</Button>

          {#if report}
            <p class="done">
              <Icon name="check" />
              {t('int-rb-done', { tracks: report.tracks, playlists: report.playlists })}
            </p>
            <code class="path">{report.path}</code>
          {/if}
        </div>

        <div>
          <h3>{t('int-rb-how')}</h3>
          <ol class="steps">
            {#each steps as s (s)}<li>{t(s)}</li>{/each}
          </ol>
        </div>
      </div>
    </section>

    <div class="soon">
      {#each list.filter((i) => i.id !== 'rekordbox') as i (i.id)}
        <section class="card dim">
          <header><Icon name="plug" size={16} /><h2>{i.name}</h2></header>
          <span class="muted">{t('soon')}</span>
        </section>
      {/each}
    </div>
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px;
    max-width: 980px;
  }
  h1 {
    margin: 0 0 16px;
    font-size: 18px;
  }
  .card {
    padding: 16px 20px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .card header {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--accent);
  }
  h2 {
    margin: 0;
    font-size: 15px;
    color: var(--text);
  }
  h3 {
    margin: 0 0 10px;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .ok {
    padding: 1px 8px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success);
    font-size: 11px;
    font-weight: 600;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .small {
    font-size: 11.5px;
    margin: 8px 0 14px;
  }
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 28px;
    margin-top: 14px;
  }
  .opt {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-bottom: 8px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    font-size: 12.5px;
    cursor: pointer;
  }
  .opt.off {
    opacity: 0.5;
    cursor: default;
  }
  .opt input {
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .opt span {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .opt em {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-style: normal;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .steps {
    margin: 0;
    padding-left: 18px;
    font-size: 12.5px;
    line-height: 1.7;
    color: var(--text-muted);
  }
  .done {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 14px 0 4px;
    color: var(--success);
    font-size: 12.5px;
  }
  .path {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font: 11.5px var(--font-mono);
    color: var(--text-muted);
  }
  .soon {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 12px;
    margin-top: 16px;
  }
  .dim {
    opacity: 0.6;
  }
</style>
