<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    kind = 'secondary',
    icon,
    onclick,
    disabled = false,
    title,
    children,
  }: {
    kind?: 'primary' | 'secondary' | 'outline' | 'ghost';
    icon?: IconName;
    onclick?: () => void;
    disabled?: boolean;
    title?: string;
    children: Snippet;
  } = $props();
</script>

<button class="btn {kind}" {onclick} {disabled} {title}>
  {#if icon}<Icon name={icon} />{/if}
  {@render children()}
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 14px;
    border-radius: var(--radius-md);
    border: 1px solid transparent;
    font-weight: 600;
    cursor: pointer;
    transition: filter 120ms;
  }
  .btn:hover:not(:disabled) {
    filter: brightness(1.12);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .primary {
    background: var(--accent);
    color: var(--accent-contrast);
  }
  .secondary {
    background: var(--surface-3);
  }
  .outline {
    background: transparent;
    border-color: var(--border);
  }
  .ghost {
    background: transparent;
    color: var(--text-muted);
  }
</style>
