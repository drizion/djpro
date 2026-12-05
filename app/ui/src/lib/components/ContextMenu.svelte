<!-- Menu de contexto do app (clique direito): substitui o menu do navegador. Fecha com Esc,
     clique fora, rolagem ou troca de janela; setas e Enter funcionam sem tirar o foco do campo. -->
<script lang="ts">
  import Icon from './ui/Icon.svelte';
  import { isAction, placeMenu, stepIndex } from '../contextmenu';
  import { closeMenu, menu } from '../stores/contextMenu.svelte';

  let el = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0 });
  let ready = $state(false);
  let active = $state(-1);

  $effect(() => {
    if (!menu.open) {
      ready = false;
      active = -1;
      return;
    }
    void menu.items;
    // Depois de desenhar, mede e ajusta para caber na janela.
    queueMicrotask(() => {
      if (!el) return;
      pos = placeMenu(menu.x, menu.y, { width: el.offsetWidth, height: el.offsetHeight }, { width: window.innerWidth, height: window.innerHeight });
      ready = true;
    });
  });

  async function choose(i: number): Promise<void> {
    const it = menu.items[i];
    if (!it || !isAction(it) || it.disabled) return;
    closeMenu();
    await it.run();
  }

  function onkey(e: KeyboardEvent): void {
    if (!menu.open) return;
    if (e.key === 'Escape') closeMenu();
    else if (e.key === 'ArrowDown') active = stepIndex(menu.items, active, 1);
    else if (e.key === 'ArrowUp') active = stepIndex(menu.items, active, -1);
    else if (e.key === 'Enter' && active >= 0) void choose(active);
    else if (e.key === 'Tab') closeMenu();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function outside(e: Event): void {
    if (menu.open && !(e.target instanceof Node && el?.contains(e.target))) closeMenu();
  }
</script>

<svelte:window
  onkeydowncapture={onkey}
  onmousedowncapture={outside}
  onwheel={outside}
  onresize={closeMenu}
  onblur={closeMenu}
/>

{#if menu.open}
  <!-- O mousedown não tira o foco do campo de texto que estava em uso. -->
  <div
    class="menu"
    bind:this={el}
    role="menu"
    tabindex="-1"
    style:left="{pos.left}px"
    style:top="{pos.top}px"
    style:visibility={ready ? 'visible' : 'hidden'}
    onmousedown={(e) => e.preventDefault()}
    oncontextmenu={(e) => e.preventDefault()}
  >
    {#each menu.items as it, i (i)}
      {#if it.kind === 'separator'}
        <div class="sep" role="separator"></div>
      {:else if it.kind === 'header'}
        <div class="head">{it.label}</div>
      {:else}
        <button
          class="mi"
          class:active={active === i}
          class:danger={it.danger}
          class:primary={it.primary}
          role="menuitem"
          disabled={it.disabled}
          onmouseenter={() => (active = i)}
          onclick={() => choose(i)}
        >
          <span class="ico">{#if it.icon}<Icon name={it.icon} size={14} />{/if}</span>
          <span class="lbl">{it.label}</span>
          {#if it.shortcut}<span class="key num">{it.shortcut}</span>{/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 200;
    min-width: 200px;
    max-width: 320px;
    padding: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.6);
    animation: in 90ms ease-out;
  }
  .head {
    padding: 6px 10px 4px;
    color: var(--text-dim);
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sep {
    height: 1px;
    margin: 4px 0;
    background: var(--border);
  }
  .mi {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    background: none;
    border: 0;
    border-radius: 6px;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .mi .ico {
    flex: none;
    width: 16px;
    display: inline-flex;
    color: var(--text-muted);
  }
  .mi .lbl {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mi .key {
    margin-left: 16px;
    color: var(--text-dim);
    font-size: 11px;
  }
  .mi.active:not(:disabled) {
    background: var(--surface-3);
  }
  .mi.primary {
    color: var(--accent);
    font-weight: 600;
  }
  .mi.primary .ico {
    color: var(--accent);
  }
  .mi.danger:not(:disabled) {
    color: var(--danger);
  }
  .mi.danger .ico {
    color: var(--danger);
  }
  .mi:disabled {
    color: var(--text-dim);
    cursor: default;
  }
  @keyframes in {
    from { opacity: 0; transform: scale(0.98); }
  }
</style>
