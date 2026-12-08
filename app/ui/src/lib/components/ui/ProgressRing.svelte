<!-- Círculo de progresso com a porcentagem dentro. Sem `value`, gira (andamento desconhecido). -->
<script lang="ts">
  let { value = null, size = 24 }: { value?: number | null; size?: number } = $props();

  const stroke = 2.5;
  const r = $derived((size - stroke) / 2);
  const circ = $derived(2 * Math.PI * r);
  const pct = $derived(value == null ? null : Math.max(0, Math.min(100, Math.round(value * 100))));
</script>

<span class="ring" class:spin={pct == null} style:width="{size}px" style:height="{size}px" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct ?? undefined}>
  <svg width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true">
    <circle cx={size / 2} cy={size / 2} {r} fill="none" stroke="var(--surface-3)" stroke-width={stroke} />
    <circle
      cx={size / 2}
      cy={size / 2}
      {r}
      fill="none"
      stroke="var(--accent)"
      stroke-width={stroke}
      stroke-linecap="round"
      stroke-dasharray="{pct == null ? circ * 0.28 : (circ * pct) / 100} {circ}"
      transform="rotate(-90 {size / 2} {size / 2})"
    />
  </svg>
  {#if pct != null}<b class="num" style:font-size="{Math.round(size * 0.36)}px">{pct}</b>{/if}
</span>

<style>
  .ring {
    position: relative;
    display: inline-grid;
    place-items: center;
    flex: none;
  }
  svg {
    position: absolute;
    inset: 0;
    transition: stroke-dasharray 0.15s linear;
  }
  b {
    position: relative;
    color: var(--text);
    font-weight: 700;
    line-height: 1;
  }
  .spin svg {
    animation: turn 0.9s linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
</style>
