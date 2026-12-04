<!-- Painel "Parecidas" do inspetor (spec §7.6, similaridade básica): as 10 faixas que mais se
     parecem com as selecionadas, com o porquê (timbre, BPM, tom). Os pesos ficam guardados. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../ui/Icon.svelte';
  import { t, tError } from '../../i18n';
  import { ipc, isIpcError, onSignatureEvents, type SimilarResult, type SimilarWeights, type TrackRow } from '../../ipc';
  import { selectRow } from '../../stores/library.svelte';
  import { toast } from '../../stores/toast.svelte';

  let { rows }: { rows: TrackRow[] } = $props();

  const STORE = 'djpro.similarWeights';
  const DEFAULT: SimilarWeights = { timbre: 1, bpm: 0.5, key: 0.3 };

  function loadWeights(): SimilarWeights {
    try {
      const w = JSON.parse(localStorage.getItem(STORE) ?? 'null') as Partial<SimilarWeights> | null;
      return { ...DEFAULT, ...(w ?? {}) };
    } catch {
      return { ...DEFAULT };
    }
  }

  let weights = $state<SimilarWeights>(loadWeights());
  let showWeights = $state(false);
  let result = $state<SimilarResult | null>(null);
  let loading = $state(false);
  let analyzing = $state<{ done: number; total: number } | null>(null);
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

  // Recalcula quando muda a seleção (com um pequeno atraso, para não pesquisar a cada seta).
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void key;
    clearTimeout(timer);
    timer = setTimeout(() => void load(), 150);
    return () => clearTimeout(timer);
  });

  function setWeight(k: keyof SimilarWeights, v: number): void {
    weights = { ...weights, [k]: v };
    localStorage.setItem(STORE, JSON.stringify(weights));
    void load();
  }

  async function analyze(): Promise<void> {
    analyzing = { done: 0, total: 0 };
    try {
      await ipc.signatureStart();
    } catch (e) {
      analyzing = null;
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }

  onMount(() => {
    let off: (() => void) | undefined;
    void onSignatureEvents({
      progress: (p) => (analyzing = { done: p.done, total: p.total ?? 0 }),
      done: () => {
        analyzing = null;
        void load();
      },
      failed: (e) => {
        analyzing = null;
        toast(tError(e.code), 'error');
      },
    }).then((u) => (off = u));
    return () => off?.();
  });

  const pct = (x: number): number => Math.round(x * 100);
  /** Tom da referência (a primeira selecionada) para explicar a relação. */
  const refKey = $derived(rows[0]?.key ?? null);

  function why(item: SimilarResult['items'][number]): string[] {
    const parts = [t('sim-timbre', { pct: pct(item.timbre) })];
    if (item.row.bpm != null) parts.push(t('sim-bpm', { bpm: item.row.bpm.toFixed(0) }));
    const k = item.row.key ?? '';
    if (item.key === 'same') parts.push(t('sim-key-same', { key: k }));
    else if (item.key === 'compatible') parts.push(t('sim-key-compatible', { from: refKey ?? '', to: k }));
    else if (item.key === 'clash') parts.push(t('sim-key-clash', { key: k }));
    return parts;
  }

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
      {#if analyzing}
        <p class="muted num">{t('dup-sig-progress', analyzing)}</p>
        {#if analyzing.total}<progress max={analyzing.total} value={analyzing.done}></progress>{/if}
      {:else}
        <button class="link" onclick={analyze}><Icon name="waveform" size={13} /> {t('dup-sig-start')}</button>
      {/if}
    </div>
  {:else if result && !result.items.length}
    <p class="muted">{t('sim-empty')}</p>
  {:else if result}
    <ol>
      {#each result.items as item (item.row.id)}
        <li>
          <button title={item.row.rel_path} onclick={() => selectRow(item.row)}>
            <span class="score num" style:--p="{pct(item.score)}%"><b>{pct(item.score)}</b></span>
            <span class="text">
              <strong>{item.row.title ?? item.row.rel_path.split('/').pop()}</strong>
              {#if item.row.artist}<span class="artist">{item.row.artist}</span>{/if}
              <span class="why">{why(item).join(' · ')}</span>
            </span>
          </button>
        </li>
      {/each}
    </ol>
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
  ol {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li button {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    width: 100%;
    padding: 6px 6px;
    background: none;
    border: 0;
    border-radius: var(--radius-md);
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  li button:hover {
    background: var(--surface-2);
  }
  .score {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: conic-gradient(var(--accent) var(--p), var(--surface-3) 0);
    color: var(--text);
    font-size: 10.5px;
    font-weight: 700;
    position: relative;
  }
  .score::before {
    content: '';
    position: absolute;
    inset: 3px;
    border-radius: 50%;
    background: var(--surface-1);
  }
  .score b {
    position: relative;
  }
  .text {
    display: grid;
    min-width: 0;
    font-size: 12px;
  }
  .text strong,
  .artist,
  .why {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .artist {
    color: var(--text-muted);
  }
  .why {
    color: var(--text-dim);
    font-size: 11px;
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
</style>
