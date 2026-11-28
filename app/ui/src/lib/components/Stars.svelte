<!-- Nota de 0 a 5. Clicar na estrela atual zera. -->
<script lang="ts">
  let {
    value,
    size = 12,
    onchange,
    various = false,
  }: { value: number; size?: number; onchange?: (n: number) => void; various?: boolean } = $props();
</script>

<span class="stars" class:interactive={!!onchange} class:various role={onchange ? 'radiogroup' : 'img'} aria-label="{value}/5">
  {#each [1, 2, 3, 4, 5] as n (n)}
    {#if onchange}
      <button
        type="button"
        class:on={!various && n <= value}
        aria-label={String(n)}
        onclick={(e) => {
          e.stopPropagation();
          onchange(n === value ? 0 : n);
        }}
      >
        <svg width={size} height={size} viewBox="0 0 24 24"><path d="M12 3l2.8 5.7 6.2.9-4.5 4.4 1.1 6.2L12 17.3 6.4 20.2l1.1-6.2L3 9.6l6.2-.9z" /></svg>
      </button>
    {:else}
      <svg class:on={n <= value} width={size} height={size} viewBox="0 0 24 24"><path d="M12 3l2.8 5.7 6.2.9-4.5 4.4 1.1 6.2L12 17.3 6.4 20.2l1.1-6.2L3 9.6l6.2-.9z" /></svg>
    {/if}
  {/each}
</span>

<style>
  .stars {
    display: inline-flex;
    gap: 2px;
    vertical-align: middle;
  }
  svg {
    fill: none;
    stroke: var(--text-dim);
    stroke-width: 1.6;
    stroke-linejoin: round;
  }
  svg.on,
  button.on svg {
    fill: var(--rating);
    stroke: var(--rating);
  }
  button {
    display: flex;
    padding: 0;
    background: none;
    border: 0;
    cursor: pointer;
  }
  .interactive:hover button svg {
    stroke: var(--rating);
  }
  .interactive button:hover ~ button svg {
    stroke: var(--text-dim);
  }
</style>
