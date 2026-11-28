<!-- Árvore de pastas da prévia de exportação (spec §9.3). -->
<script lang="ts">
  import Icon from './ui/Icon.svelte';
  import ExportTree from './ExportTree.svelte';
  import { fmt, t } from '../i18n';
  import type { ExportNode } from '../ipc';

  let { node, depth = 0 }: { node: ExportNode; depth?: number } = $props();
  let openState = $state<boolean | null>(null);
  // Raiz e primeiro nível começam abertos; o resto, fechado (bibliotecas grandes).
  const open = $derived(openState ?? depth < 2);
</script>

<div class="node" style:--depth={depth}>
  <button class="row" class:warn={node.warn} onclick={() => (openState = !open)} disabled={!node.children.length && !node.samples.length}>
    <span class="caret" class:open>{node.children.length || node.samples.length ? '▸' : ''}</span>
    <Icon name="folder" size={14} />
    <span class="name">{node.name}</span>
    {#if node.warn}<span class="w" title={t('exp-fallback-hint')}>⚠</span>{/if}
    <span class="n num">{fmt.number(node.count)}</span>
  </button>
  {#if open}
    {#each node.children as c (c.name)}
      <ExportTree node={c} depth={depth + 1} />
    {/each}
    {#if !node.children.length}
      {#each node.samples as s (s)}
        <div class="file" style:--depth={depth + 1}><Icon name="music" size={13} /> {s}</div>
      {/each}
      {#if node.count > node.samples.length}
        <div class="file more" style:--depth={depth + 1}>{t('exp-more', { count: node.count - node.samples.length })}</div>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .row,
  .file {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 3px 8px 3px calc(8px + var(--depth) * 16px);
    background: none;
    border: 0;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
  }
  .row:hover:not(:disabled) {
    background: var(--surface-2);
  }
  .row:disabled {
    cursor: default;
  }
  .caret {
    width: 10px;
    color: var(--text-dim);
    transition: transform 0.1s;
  }
  .caret.open {
    transform: rotate(90deg);
  }
  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .row.warn .name {
    color: var(--warning);
  }
  .w {
    color: var(--warning);
  }
  .n {
    margin-left: auto;
    color: var(--text-muted);
    font-size: 11.5px;
  }
  .file {
    cursor: default;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: 11.5px;
  }
  .file.more {
    color: var(--text-dim);
    font-family: inherit;
    padding-left: calc(8px + var(--depth) * 16px + 19px);
  }
</style>
