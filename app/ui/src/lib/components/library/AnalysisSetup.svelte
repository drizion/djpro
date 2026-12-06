<!-- Convite para analisar o som das faixas: aparece quando o DJ pede "Parecidas" e ainda não há
     análise. Oferece analisar tudo e deixar automático (recomendado), só uma vez, ou só algumas
     pastas. Também mostra o andamento. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from '../ui/Button.svelte';
  import { t } from '../../i18n';
  import { ipc, type SourceFolders } from '../../ipc';
  import { analysis, cancelAnalysis, setAutoAnalyze, startAnalysis } from '../../stores/analysis.svelte';

  type Mode = 'auto' | 'once' | 'folders';

  let mode = $state<Mode>('auto');
  let sources = $state<SourceFolders[]>([]);
  let chosen = $state<Record<number, boolean>>({});

  onMount(() => {
    void ipc
      .foldersList()
      .then((s) => {
        sources = s;
        chosen = Object.fromEntries(s.map((x) => [x.id, true]));
      })
      .catch(() => {
        /* sem lista de pastas a opção "escolher pastas" só fica vazia */
      });
  });

  const picked = $derived(sources.filter((s) => chosen[s.id]).map((s) => s.id));
  const canStart = $derived(mode !== 'folders' || picked.length > 0);

  /** Último trecho do caminho, para a lista ficar legível. */
  function label(path: string): string {
    const parts = path.replace(/\\/g, '/').split('/').filter(Boolean);
    return parts.at(-1) ?? path;
  }

  async function start(): Promise<void> {
    if (mode === 'auto') setAutoAnalyze(true);
    await startAnalysis(mode === 'folders' ? picked : undefined);
  }
</script>

<section class="setup" aria-label={t('analysis-title')}>
  <h3>{t('analysis-title')}</h3>
  <p class="why">{t('analysis-why')}</p>

  {#if analysis.progress}
    <div class="running">
      <p class="num">
        {analysis.progress.total ? t('dup-sig-progress', analysis.progress) : t('dup-sig-running')}
      </p>
      {#if analysis.progress.total}<progress max={analysis.progress.total} value={analysis.progress.done}></progress>{/if}
      <p class="hint">{t('analysis-background')}</p>
      <Button kind="ghost" onclick={cancelAnalysis}>{t('dup-sig-cancel')}</Button>
    </div>
  {:else}
    <div class="choices" role="radiogroup" aria-label={t('analysis-title')}>
      <label class:on={mode === 'auto'}>
        <input type="radio" name="analysis-mode" value="auto" bind:group={mode} />
        <span class="body">
          <strong>{t('analysis-auto')} <em>{t('analysis-recommended')}</em></strong>
          <span class="desc">{t('analysis-auto-desc')}</span>
        </span>
      </label>
      <label class:on={mode === 'once'}>
        <input type="radio" name="analysis-mode" value="once" bind:group={mode} />
        <span class="body">
          <strong>{t('analysis-once')}</strong>
          <span class="desc">{t('analysis-once-desc')}</span>
        </span>
      </label>
      <label class:on={mode === 'folders'}>
        <input type="radio" name="analysis-mode" value="folders" bind:group={mode} />
        <span class="body">
          <strong>{t('analysis-folders')}</strong>
          <span class="desc">{t('analysis-folders-desc')}</span>
        </span>
      </label>
    </div>

    {#if mode === 'folders'}
      <ul class="folders" aria-label={t('analysis-folders')}>
        {#each sources as s (s.id)}
          <li>
            <label>
              <input type="checkbox" bind:checked={chosen[s.id]} />
              <span class="name" title={s.root_path}>{label(s.root_path)}</span>
              <span class="count num">{t('analysis-folder-tracks', { count: s.tracks })}</span>
            </label>
          </li>
        {/each}
      </ul>
    {/if}

    <div class="actions">
      <Button kind="primary" icon="waveform" disabled={!canStart} onclick={start}>{t('analysis-start')}</Button>
    </div>
    <p class="hint">{t('analysis-settings-hint')}</p>
  {/if}
</section>

<style>
  .setup {
    display: grid;
    gap: 12px;
    padding: 4px 2px;
    font-size: 12.5px;
  }
  h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
  }
  p {
    margin: 0;
  }
  .why {
    color: var(--text-muted);
    line-height: 1.5;
  }
  .choices {
    display: grid;
    gap: 8px;
  }
  .choices label {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 12px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    cursor: pointer;
  }
  .choices label.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface-1));
  }
  .choices input {
    margin-top: 2px;
    accent-color: var(--accent);
  }
  .body {
    display: grid;
    gap: 2px;
  }
  .body strong em {
    margin-left: 6px;
    padding: 1px 6px;
    border-radius: 99px;
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    color: var(--accent);
    font-size: 10.5px;
    font-style: normal;
    font-weight: 700;
  }
  .desc {
    color: var(--text-muted);
    line-height: 1.4;
  }
  .folders {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 6px 8px;
    max-height: 160px;
    overflow-y: auto;
    list-style: none;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .folders label {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 2px;
    cursor: pointer;
  }
  .folders input {
    accent-color: var(--accent);
  }
  .name {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .count {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
  }
  .hint {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .running {
    display: grid;
    gap: 8px;
    justify-items: start;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--accent);
  }
</style>
