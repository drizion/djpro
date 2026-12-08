<!-- Painel que abre sob um botão (menus e painéis da barra da Biblioteca). Fica na tela mesmo
     com a janela estreita: é posicionado com `fixed` e preso às bordas. Fecha com Esc, clique fora
     ou ao redimensionar a janela. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    trigger,
    children,
    align = 'left',
    label,
    minWidth = 260,
  }: {
    /** Desenha o botão; precisa ligar `aria-expanded` e chamar `toggle` no clique. */
    trigger: Snippet<[{ open: boolean; toggle: () => void }]>;
    /** O conteúdo; `close` fecha o painel. */
    children: Snippet<[() => void]>;
    align?: 'left' | 'right';
    label: string;
    minWidth?: number;
  } = $props();

  let open = $state(false);
  let root = $state<HTMLElement>();
  let panel = $state<HTMLElement>();
  let pos = $state({ left: 0, top: 0, maxHeight: 400 });

  function place(): void {
    if (!root) return;
    const r = root.getBoundingClientRect();
    const w = panel?.offsetWidth ?? minWidth;
    const left = align === 'right' ? r.right - w : r.left;
    pos = {
      left: Math.max(8, Math.min(left, window.innerWidth - w - 8)),
      top: r.bottom + 6,
      maxHeight: Math.max(160, window.innerHeight - r.bottom - 20),
    };
  }

  function close(): void {
    open = false;
  }
  function toggle(): void {
    open = !open;
  }

  $effect(() => {
    if (open) queueMicrotask(place);
  });

  function onkey(e: KeyboardEvent): void {
    if (open && e.key === 'Escape') {
      e.stopPropagation();
      open = false;
      root?.querySelector<HTMLElement>('button')?.focus();
    }
  }
  function outside(e: Event): void {
    if (open && e.target instanceof Node && !root?.contains(e.target) && !panel?.contains(e.target)) open = false;
  }
</script>

<svelte:window onkeydowncapture={onkey} onmousedowncapture={outside} onresize={close} onblur={close} />

<span class="pop" bind:this={root}>
  {@render trigger({ open, toggle })}
  {#if open}
    <div
      class="panel"
      bind:this={panel}
      role="dialog"
      aria-label={label}
      style:left="{pos.left}px"
      style:top="{pos.top}px"
      style:max-height="{pos.maxHeight}px"
      style:min-width="{minWidth}px"
    >
      {@render children(close)}
    </div>
  {/if}
</span>

<style>
  .pop {
    display: inline-flex;
    flex: none;
  }
  .panel {
    position: fixed;
    z-index: 150;
    max-width: calc(100vw - 16px);
    overflow-y: auto;
    padding: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.6);
    animation: in 90ms ease-out;
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
</style>
