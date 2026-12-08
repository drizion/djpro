<!-- Interruptor de Ajustes (role=switch). -->
<script lang="ts">
  let { checked, label, onchange }: { checked: boolean; label: string; onchange: (on: boolean) => void } = $props();
</script>

<button class="tg" class:on={checked} role="switch" aria-checked={checked} aria-label={label} onclick={() => onchange(!checked)}>
  <i></i>
</button>

<style>
  .tg {
    position: relative;
    flex: none;
    width: 44px;
    height: 24px;
    padding: 0;
    background: var(--surface-3);
    border: 1px solid var(--border);
    border-radius: 12px;
    cursor: pointer;
  }
  i {
    position: absolute;
    top: 3px;
    left: 4px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-dim);
    transition: transform 0.12s;
  }
  .tg.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .tg.on i {
    background: var(--accent-contrast);
    transform: translateX(19px);
  }
  .tg:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
