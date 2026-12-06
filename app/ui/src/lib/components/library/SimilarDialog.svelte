<!-- "Encontrar parecidas" (menu de contexto): abre uma janela com as faixas que mais se parecem com
     a(s) escolhida(s). Se o som das faixas ainda não foi analisado, antes disso convida o DJ a
     analisar (tudo, automático ou por pasta). -->
<script lang="ts">
  import AnalysisSetup from './AnalysisSetup.svelte';
  import SimilarList from './SimilarList.svelte';
  import Icon from '../ui/Icon.svelte';
  import { t, tError } from '../../i18n';
  import { ipc, isIpcError, type SimilarResult, type TrackRow } from '../../ipc';
  import { loadWeights } from '../../similar';
  import { analysis } from '../../stores/analysis.svelte';
  import { toast } from '../../stores/toast.svelte';

  let { rows, onclose }: { rows: TrackRow[]; onclose: () => void } = $props();

  let result = $state<SimilarResult | null>(null);
  let loading = $state(true);
  let generation = 0;
  /** Análises concluídas desde que a janela abriu: se houve e ainda não há timbre, a faixa não deu. */
  const baseline = analysis.finished;
  const ranHere = $derived(analysis.finished > baseline);

  const ids = $derived(rows.slice(0, 20).map((r) => r.id));
  const first = $derived(rows[0]);
  const subject = $derived(
    rows.length === 1 && first
      ? [first.artist, first.title ?? first.rel_path.split('/').pop()].filter(Boolean).join(' — ')
      : t('menu-tracks', { count: rows.length }),
  );

  async function load(): Promise<void> {
    const mine = ++generation;
    loading = true;
    try {
      const r = await ipc.similarTracks(ids, loadWeights());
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

  // Carrega ao abrir e de novo a cada análise concluída (as parecidas aparecem sozinhas).
  $effect(() => {
    void analysis.finished;
    void load();
  });
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<div class="backdrop" role="presentation" onclick={onclose}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-label={t('sim-title')}
    onclick={(e) => e.stopPropagation()}
    onkeydown={() => {}}
    tabindex="-1"
  >
    <header>
      <Icon name="search" size={18} />
      <h2>{t('sim-title')}</h2>
      <button class="close" aria-label={t('history-close')} onclick={onclose}><Icon name="x" /></button>
    </header>
    <p class="subject">{t('simd-with')} <strong>{subject}</strong></p>

    {#if loading && !result}
      <p class="muted">{t('simd-loading')}</p>
    {:else if result && !result.analyzed}
      {#if ranHere && !analysis.progress}
        <p class="muted">{t('simd-track-failed')}</p>
      {:else}
        <AnalysisSetup />
      {/if}
    {:else if result && !result.items.length}
      <p class="muted">{t('sim-empty')}</p>
    {:else if result}
      <div class="list">
        <SimilarList {result} refKey={first?.key ?? null} onpick={onclose} />
      </div>
      {#if result.with_timbre < result.total}
        <p class="muted small">{t('sim-coverage', { done: result.with_timbre, total: result.total })}</p>
      {/if}
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.6);
    z-index: 40;
  }
  .dialog {
    display: grid;
    gap: 12px;
    width: 560px;
    max-width: calc(100vw - 48px);
    max-height: 78vh;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 20px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.6);
    outline: none;
  }
  header {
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
  .close {
    margin-left: auto;
    display: flex;
    background: none;
    border: 0;
    color: var(--text-muted);
    cursor: pointer;
  }
  .subject {
    margin: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .subject strong {
    color: var(--text);
  }
  .list {
    max-height: 52vh;
    overflow-y: auto;
  }
  .muted {
    margin: 0;
    color: var(--text-dim);
    font-size: 12.5px;
  }
  .small {
    font-size: 11px;
  }
</style>
