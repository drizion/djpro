<!-- Passo 3: escaneando (spec §6.4). Contadores ao vivo, ondas passando pelas pastas. -->
<script lang="ts">
  import Button from '../components/ui/Button.svelte';
  import Wizard from '../components/Wizard.svelte';
  import { fmt, t } from '../i18n';
  import { go } from '../stores/router.svelte';
  import { cancelScan, fraction, scan } from '../stores/scan.svelte';

  const frac = $derived(fraction(scan.progress));
  const bars = Array.from({ length: 48 }, (_, i) => 0.35 + 0.65 * Math.abs(Math.sin(i * 1.7)));
</script>

<Wizard step={2}>
  <h1>{t('scan-title')}</h1>

  <div class="waves" aria-hidden="true">
    {#each bars as h, i (i)}
      <span style:--h={h} style:--d="{(i % 12) * 80}ms"></span>
    {/each}
  </div>

  {#if scan.status === 'failed'}
    <p class="error" role="alert">{scan.error}</p>
    <Button kind="outline" onclick={() => go('wizard-folder')}>{t('action-back')}</Button>
  {:else}
    <p class="stage">{t(scan.progress?.stage_key ?? 'scan-stage-discover')}</p>
    <p class="count num">
      {#if scan.progress?.total != null}
        {t('scan-progress', { done: fmt.number(scan.progress.done), total: fmt.number(scan.progress.total) })}
      {:else}
        {t('scan-found', { count: scan.progress?.done ?? 0 })}
      {/if}
    </p>
    <div class="bar" class:indeterminate={frac === null}>
      <span style:width="{(frac ?? 0.3) * 100}%"></span>
    </div>
    <Button kind="ghost" onclick={cancelScan}>{t('scan-cancel')}</Button>
  {/if}
</Wizard>

<style>
  h1 {
    margin: 64px 0 40px;
    font-size: 26px;
  }
  .waves {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 120px;
  }
  .waves span {
    width: 6px;
    height: calc(var(--h) * 100%);
    border-radius: 3px;
    background: linear-gradient(var(--waveform-low), var(--waveform-mid), var(--waveform-low));
    animation: pulse 1.1s ease-in-out infinite alternate;
    animation-delay: var(--d);
  }
  @keyframes pulse {
    from {
      transform: scaleY(0.35);
      opacity: 0.6;
    }
    to {
      transform: scaleY(1);
      opacity: 1;
    }
  }
  .stage {
    margin: 40px 0 4px;
    color: var(--text-muted);
  }
  .count {
    margin: 0 0 16px;
    font-size: 22px;
    font-weight: 600;
  }
  .bar {
    width: 480px;
    height: 6px;
    margin-bottom: 24px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 200ms;
  }
  .bar.indeterminate span {
    animation: slide 1.2s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  .error {
    color: var(--danger);
    margin: 32px 0 16px;
  }
</style>
