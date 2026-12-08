<!-- Cartão de Ajustes: título opcional, selo/ação à direita e conteúdo. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    title,
    hint,
    badge,
    actions,
    children,
  }: { title?: string; hint?: string; badge?: string; actions?: Snippet; children?: Snippet } = $props();
</script>

<section class="card">
  {#if title}
    <header>
      <h2>{title}</h2>
      {#if badge}<span class="badge">{badge}</span>{/if}
      {#if actions}<span class="actions">{@render actions()}</span>{/if}
    </header>
  {/if}
  {#if hint}<p class="hint">{hint}</p>{/if}
  {#if children}<div class="body">{@render children()}</div>{/if}
</section>

<style>
  .card {
    padding: 18px 22px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .actions {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 12px;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 8px;
    border: 1px solid color-mix(in srgb, var(--warning) 50%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--warning) 14%, transparent);
    color: var(--warning);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.6px;
    text-transform: uppercase;
  }
  .hint {
    margin: 8px 0 0;
    max-width: 620px;
    color: var(--text-muted);
    font-size: 12.5px;
    line-height: 1.55;
  }
  .body {
    margin-top: 14px;
  }
  .body:first-child {
    margin-top: 0;
  }
</style>
