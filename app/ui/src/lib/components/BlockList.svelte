<!-- Lista de blocos montável (spec §9.1/§9.2): arraste da paleta para a lista, arraste os blocos
     para reordenar. Cliques servem de alternativa ao arrastar (teclado e toque). -->
<script lang="ts" generics="T extends { kind: string }">
  import type { Snippet } from 'svelte';
  import Icon from './ui/Icon.svelte';
  import { t } from '../i18n';

  let {
    items = $bindable(),
    kinds,
    make,
    label,
    body,
    onchange,
  }: {
    items: T[];
    kinds: readonly string[];
    make: (kind: string) => T;
    label: (kind: string) => string;
    body: Snippet<[T, number]>;
    onchange: () => void;
  } = $props();

  type Drag = { from: 'palette'; kind: string } | { from: 'list'; index: number };
  let drag: Drag | null = null;
  let over = $state<number | null>(null);

  function add(kind: string, at = items.length): void {
    items.splice(at, 0, make(kind));
    onchange();
  }

  function remove(i: number): void {
    items.splice(i, 1);
    onchange();
  }

  function move(from: number, to: number): void {
    if (to < 0 || to >= items.length || from === to) return;
    const [it] = items.splice(from, 1);
    items.splice(to, 0, it as T);
    onchange();
  }

  function drop(at: number): void {
    over = null;
    if (!drag) return;
    if (drag.from === 'palette') add(drag.kind, at);
    else move(drag.index, at > drag.index ? at - 1 : at);
    drag = null;
  }
</script>

<div class="palette" role="group" aria-label={t('exp-blocks-available')}>
  {#each kinds as k (k)}
    <button
      class="chip"
      draggable="true"
      ondragstart={(e) => {
        drag = { from: 'palette', kind: k };
        e.dataTransfer?.setData('text/plain', k);
      }}
      onclick={() => add(k)}
    >
      <Icon name="plus" size={12} />{label(k)}
    </button>
  {/each}
</div>

<ol
  class="list"
  class:empty={!items.length}
  ondragover={(e) => e.preventDefault()}
  ondrop={(e) => {
    e.preventDefault();
    drop(items.length);
  }}
>
  {#each items as item, i (i)}
    <li
      class:over={over === i}
      draggable="true"
      ondragstart={() => (drag = { from: 'list', index: i })}
      ondragover={(e) => {
        e.preventDefault();
        over = i;
      }}
      ondragleave={() => (over = null)}
      ondrop={(e) => {
        e.preventDefault();
        e.stopPropagation();
        drop(i);
      }}
    >
      <span class="grip" aria-hidden="true">⋮⋮</span>
      <strong>{label(item.kind)}</strong>
      <span class="body">{@render body(item, i)}</span>
      <span class="ctl">
        <button aria-label={t('exp-move-up')} disabled={i === 0} onclick={() => move(i, i - 1)}>↑</button>
        <button aria-label={t('exp-move-down')} disabled={i === items.length - 1} onclick={() => move(i, i + 1)}>↓</button>
        <button aria-label={t('exp-remove')} onclick={() => remove(i)}><Icon name="x" size={12} /></button>
      </span>
    </li>
  {:else}
    <li class="hint">{t('exp-drop-here')}</li>
  {/each}
</ol>

<style>
  .palette {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 10px;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px 10px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 11.5px;
    cursor: grab;
  }
  .chip:hover {
    color: var(--accent);
    border-color: var(--accent);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 8px;
    list-style: none;
    background: var(--bg);
    border: 1px dashed var(--border);
    border-radius: var(--radius-md);
    min-height: 44px;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    font-size: 12px;
  }
  .list li.over {
    border-color: var(--accent);
    box-shadow: 0 -2px 0 var(--accent);
  }
  .list li.hint {
    justify-content: center;
    background: none;
    border: 0;
    color: var(--text-dim);
  }
  .grip {
    color: var(--text-dim);
    cursor: grab;
    letter-spacing: -2px;
  }
  .body {
    display: flex;
    flex: 1;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    color: var(--text-muted);
  }
  .ctl {
    display: flex;
    gap: 2px;
  }
  .ctl button {
    display: flex;
    align-items: center;
    padding: 2px 6px;
    background: none;
    border: 0;
    color: var(--text-dim);
    font-size: 12px;
    cursor: pointer;
  }
  .ctl button:hover:not(:disabled) {
    color: var(--accent);
  }
  .ctl button:disabled {
    opacity: 0.3;
    cursor: default;
  }
</style>
