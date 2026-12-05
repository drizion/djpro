<!-- Passeio de boas-vindas: escurece a tela, destaca um elemento por vez e explica em poucas
     palavras. Só mostra o que já funciona (passos em tour.ts). -->
<script lang="ts">
  import Button from './ui/Button.svelte';
  import { t } from '../i18n';
  import { TOUR_STEPS, cardPosition, type Rect } from '../tour';
  import { finishTour, nextStep, prevStep, tour } from '../stores/tour.svelte';
  import { telemetry } from '../stores/telemetry.svelte';
  import { usage } from '../stores/usage.svelte';

  const step = $derived(TOUR_STEPS[tour.index] ?? TOUR_STEPS[0]!);
  const last = $derived(tour.index === TOUR_STEPS.length - 1);
  const askReports = $derived(!!step.telemetry && telemetry.available && telemetry.consent === 'unset');

  const askUsage = $derived(!!step.telemetry && usage.available && usage.consent === 'unset');

  let rect = $state<Rect | null>(null);
  let view = $state({ width: window.innerWidth, height: window.innerHeight });
  let cardEl = $state<HTMLElement>();
  let cardSize = $state({ width: 360, height: 220 });

  /** Mede o destaque do passo atual; roda de novo se a tela mudar de tamanho ou de conteúdo. */
  function measure(): void {
    view = { width: window.innerWidth, height: window.innerHeight };
    let el: Element | null = null;
    for (const name of step.targets) {
      el = document.querySelector(`[data-tour="${name}"]`);
      if (el) break;
    }
    if (el) {
      el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      const r = el.getBoundingClientRect();
      const pad = 4;
      rect = { left: r.left - pad, top: r.top - pad, width: r.width + pad * 2, height: r.height + pad * 2 };
    } else {
      rect = null;
    }
    if (cardEl) cardSize = { width: cardEl.offsetWidth, height: cardEl.offsetHeight };
  }

  $effect(() => {
    if (!tour.active) return;
    void step;
    measure();
    const timer = setInterval(measure, 300);
    window.addEventListener('resize', measure);
    return () => {
      clearInterval(timer);
      window.removeEventListener('resize', measure);
    };
  });

  const pos = $derived(cardPosition(rect, view, cardSize));

  function key(e: KeyboardEvent): void {
    if (!tour.active) return;
    if (e.key === 'Escape') finishTour();
    else if (e.key === 'ArrowRight' || e.key === 'Enter') nextStep();
    else if (e.key === 'ArrowLeft') prevStep();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function focusPrimary(el: HTMLElement): void {
    el.querySelector<HTMLElement>('.btn.primary')?.focus();
  }
</script>

<svelte:window onkeydowncapture={key} />

{#if tour.active}
  <div class="tour" role="dialog" aria-modal="true" aria-label={t('tour-aria')}>
    <!-- Bloqueia cliques no app enquanto o passeio está aberto. -->
    <div class="shield"></div>
    {#if rect}
      <div class="spot" style:left="{rect.left}px" style:top="{rect.top}px" style:width="{rect.width}px" style:height="{rect.height}px"></div>
    {:else}
      <div class="dim"></div>
    {/if}
    {#key tour.index}
      <div class="card" bind:this={cardEl} style:left="{pos.left}px" style:top="{pos.top}px" use:focusPrimary>
        <p class="count num">{t('tour-count', { n: tour.index + 1, total: TOUR_STEPS.length })}</p>
        <h2>{t(step.titleKey)}</h2>
        <p class="text">{t(step.textKey)}</p>
        {#if askReports}
          <label class="reports">
            <input type="checkbox" bind:checked={tour.sendReports} />
            <span><b>{t('tour-reports')}</b><small>{t('tour-reports-hint')}</small></span>
          </label>
        {/if}
        {#if askUsage}
          <label class="reports">
            <input type="checkbox" bind:checked={tour.sendUsage} />
            <span><b>{t('tour-usage')}</b><small>{t('tour-usage-hint')}</small></span>
          </label>
        {/if}
        <div class="row">
          {#if !last}<Button kind="ghost" onclick={finishTour}>{t('tour-skip')}</Button>{/if}
          <span class="grow"></span>
          {#if tour.index > 0}<Button kind="secondary" onclick={prevStep}>{t('tour-back')}</Button>{/if}
          <Button kind="primary" onclick={nextStep}>{last ? t('tour-finish') : tour.index === 0 ? t('tour-start') : t('tour-next')}</Button>
        </div>
      </div>
    {/key}
  </div>
{/if}

<style>
  .tour {
    position: fixed;
    inset: 0;
    z-index: 100;
  }
  .shield {
    position: absolute;
    inset: 0;
  }
  .dim {
    position: absolute;
    inset: 0;
    background: rgb(0 0 0 / 0.62);
  }
  /* A sombra gigante escurece tudo menos o destaque. */
  .spot {
    position: absolute;
    border-radius: 8px;
    box-shadow: 0 0 0 100vmax rgb(0 0 0 / 0.62);
    outline: 2px solid var(--accent);
    pointer-events: none;
    transition: all 180ms ease-out;
  }
  .card {
    position: absolute;
    width: 360px;
    max-width: calc(100vw - 24px);
    padding: 16px 18px;
    background: var(--surface-3);
    border: 1px solid var(--accent);
    border-radius: var(--radius-md);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.5);
    animation: in 160ms ease-out;
  }
  .count {
    margin: 0 0 4px;
    color: var(--text-dim);
    font-size: 11px;
  }
  h2 {
    margin: 0 0 6px;
    color: var(--text);
    font-size: 16px;
  }
  .text {
    margin: 0 0 14px;
    color: var(--text-muted);
    font-size: 13.5px;
    line-height: 1.5;
  }
  .reports {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 0 0 14px;
    padding: 10px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text);
    font-size: 13px;
    cursor: pointer;
  }
  .reports input {
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .reports small {
    display: block;
    margin-top: 2px;
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.4;
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  @keyframes in {
    from { opacity: 0; transform: translateY(4px); }
  }
</style>
