<!-- Painel "Parecidas" do inspetor (spec §7.6, similaridade básica): as 10 faixas que mais se
     parecem com as selecionadas, com o porquê (timbre, BPM, tom). Os pesos ficam guardados.
     Sem análise do som, convida a abrir a janela "Parecidas", que explica e oferece analisar. -->
<script lang="ts">
  import SimilarList from './SimilarList.svelte';
  import Icon from '../ui/Icon.svelte';
  import { t, tError } from '../../i18n';
  import { ipc, isIpcError, type SimilarResult, type SimilarWeights, type TrackRow } from '../../ipc';
  import { loadWeights, saveWeights } from '../../similar';
  import { analysis } from '../../stores/analysis.svelte';
  import { dialogs } from '../../stores/dialogs.svelte';
  import { toast } from '../../stores/toast.svelte';

  let { rows }: { rows: TrackRow[] } = $props();

  let weights = $state<SimilarWeights>(loadWeights());
  let showWeights = $state(false);
  let result = $state<SimilarResult | null>(null);
  let loading = $state(false);
  let generation = 0;

  /** As primeiras 20 selecionadas servem de referência (o centro delas). */
  const ids = $derived(rows.slice(0, 20).map((r) => r.id));
  const key = $derived(ids.join(','));

  async function load(): Promise<void> {
    const mine = ++generation;
    const query = ids;
    if (!query.length) {
      result = null;
      return;
    }
    loading = true;
    try {
      const r = await ipc.similarTracks(query, weights);
      if (mine === generation) result = r;
    } catch (e) {
      if (mine === generation) {
        result = null;
        toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
      }
    } finally {
      if (mine === generation) loading = false;
    }
  }

  // Recalcula quando muda a seleção (com um pequeno atraso, para não pesquisar a cada seta) e
  // quando uma análise do som termina.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void key;
    void analysis.finished;
    clearTimeout(timer);
    timer = setTimeout(() => void load(), 150);
    return () => clearTimeout(timer);
  });

  function setWeight(k: keyof SimilarWeights, v: number): void {
    weights = { ...weights, [k]: v };
    saveWeights(weights);
    void load();
  }

  /** Tom da referência (a primeira selecionada) para explicar a relação. */
  const refKey = $derived(rows[0]?.key ?? null);

  const sliders: { k: keyof SimilarWeights; label: string }[] = [
    { k: 'timbre', label: 'sim-weight-timbre' },
    { k: 'bpm', label: 'sim-weight-bpm' },
    { k: 'key', label: 'sim-weight-key' },
  ];
</script>

<section class="similar" aria-label={t('sim-title')}>
  <header>
    <h3>{t('sim-title')}</h3>
    {#if loading}<span class="muted">…</span>{/if}
    <button class="tune" class:on={showWeights} aria-pressed={showWeights} title={t('sim-weights')} onclick={() => (showWeights = !showWeights)}>
      <Icon name="settings" size={13} />
    </button>
  </header>

  {#if showWeights}
    <div class="weights">
      <span class="muted">{t('sim-weights')}</span>
      {#each sliders as s (s.k)}
        <label>
          <span>{t(s.label)}</span>
          <input
            type="range"
            min="0"
            max="1"
            step="0.05"
            value={weights[s.k]}
            onchange={(e) => setWeight(s.k, Number((e.currentTarget as HTMLInputElement).value))}
          />
        </label>
      {/each}
    </div>
  {/if}

  {#if result && !result.analyzed}
    <div class="analyze">
      <p>{t('sim-not-analyzed')}</p>
      {#if analysis.progress}
        <p class="muted num">
          {analysis.progress.total ? t('dup-sig-progress', analysis.progress) : t('dup-sig-running')}
        </p>
        {#if analysis.progress.total}<progress max={analysis.progress.total} value={analysis.progress.done}></progress>{/if}
      {:else}
        <button class="link" onclick={() => (dialogs.similar = rows)}><Icon name="waveform" size={13} /> {t('sim-setup-open')}</button>
      {/if}
    </div>
  {:else if result && !result.items.length}
    <p class="muted">{t('sim-empty')}</p>
  {:else if result}
    <SimilarList {result} {refKey} />
    {#if result.with_timbre < result.total}
      <p class="muted small">{t('sim-coverage', { done: result.with_timbre, total: result.total })}</p>
    {/if}
  {/if}
</section>

<style>
  .similar {
    display: grid;
    gap: 8px;
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h3 {
    margin: 0;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .tune {
    display: flex;
    margin-left: auto;
    padding: 3px;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    color: var(--text-dim);
    cursor: pointer;
  }
  .tune.on,
  .tune:hover {
    color: var(--accent);
    border-color: var(--border);
  }
  .weights {
    display: grid;
    gap: 4px;
    padding: 8px 10px;
    background: var(--surface-2);
    border-radius: var(--radius-md);
    font-size: 11.5px;
  }
  .weights label {
    display: grid;
    grid-template-columns: 90px 1fr;
    align-items: center;
    gap: 8px;
  }
  .weights input {
    accent-color: var(--accent);
  }
  .analyze {
    display: grid;
    gap: 6px;
    font-size: 12px;
  }
  .analyze p {
    margin: 0;
  }
  .muted {
    margin: 0;
    color: var(--text-dim);
    font-size: 12px;
  }
  .small {
    font-size: 11px;
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--accent);
    font-size: 12px;
    cursor: pointer;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--accent);
  }
</style>
