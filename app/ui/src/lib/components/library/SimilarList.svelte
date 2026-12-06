<!-- Lista das faixas parecidas, com a nota e o porquê (timbre, BPM, tom). Usada pelo painel do
     inspetor e pelo diálogo "Parecidas". -->
<script lang="ts">
  import { t } from '../../i18n';
  import type { SimilarResult } from '../../ipc';
  import { selectRow } from '../../stores/library.svelte';

  let {
    result,
    refKey = null,
    onpick,
  }: {
    result: SimilarResult;
    /** Tom da faixa de referência, para explicar a relação de tom. */
    refKey?: string | null;
    /** Chamado depois de escolher uma faixa da lista (o diálogo fecha). */
    onpick?: () => void;
  } = $props();

  const pct = (x: number): number => Math.round(x * 100);

  function why(item: SimilarResult['items'][number]): string[] {
    const parts = [t('sim-timbre', { pct: pct(item.timbre) })];
    if (item.row.bpm != null) parts.push(t('sim-bpm', { bpm: item.row.bpm.toFixed(0) }));
    const k = item.row.key ?? '';
    if (item.key === 'same') parts.push(t('sim-key-same', { key: k }));
    else if (item.key === 'compatible') parts.push(t('sim-key-compatible', { from: refKey ?? '', to: k }));
    else if (item.key === 'clash') parts.push(t('sim-key-clash', { key: k }));
    return parts;
  }

  function pick(row: SimilarResult['items'][number]['row']): void {
    selectRow(row);
    onpick?.();
  }
</script>

<ol>
  {#each result.items as item (item.row.id)}
    <li>
      <button title={item.row.rel_path} onclick={() => pick(item.row)}>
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

<style>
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
</style>
