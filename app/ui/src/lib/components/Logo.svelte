<script lang="ts">
  let { size = 24 }: { size?: number } = $props();
</script>

<span class="logo" style:width="{size}px" style:height="{size}px" aria-hidden="true">
  <svg viewBox="0 0 24 24" width={size} height={size}>
    <rect x="5" y="9" width="2" height="6" rx="1" />
    <rect x="9" y="6" width="2" height="12" rx="1" />
    <rect x="13" y="4" width="2" height="16" rx="1" />
    <rect x="17" y="8" width="2" height="8" rx="1" />
  </svg>
</span>

<style>
  .logo {
    display: inline-grid;
    place-items: center;
    border-radius: 25%;
    background: var(--accent);
    fill: var(--accent-contrast);
    flex: none;
  }
</style>
