<!-- Linha de configuração: rótulo e explicação à esquerda, controle à direita. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  let { label, hint, children }: { label: string; hint?: string; children: Snippet } = $props();
</script>

<div class="row">
  <div class="text">
    <span class="label">{label}</span>
    {#if hint}<p>{hint}</p>{/if}
  </div>
  <div class="ctl">{@render children()}</div>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 24px;
    padding: 14px 0;
    border-top: 1px solid var(--border);
  }
  .row:first-child {
    border-top: 0;
    padding-top: 2px;
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .label {
    font-size: 13px;
    font-weight: 600;
  }
  p {
    margin: 4px 0 0;
    max-width: 560px;
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .ctl {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
