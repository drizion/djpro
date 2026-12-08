<!-- Ajustes › Automação: análise automática, confiança mínima do BPM em lote e BPMs favoritos,
     com um exemplo ao lado de como o limite decide o que é aceito sozinho. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import Card from './Card.svelte';
  import Row from './Row.svelte';
  import Toggle from './Toggle.svelte';
  import { t } from '../../i18n';
  import { ipc, type BpmCount } from '../../ipc';
  import { BPM_BATCH_CONFIDENCE, bpmPref, setBpmConfidence, toggleFavoriteBpm } from '../../stores/library.svelte';
  import { analysis, setAutoAnalyze, startAnalysis } from '../../stores/analysis.svelte';

  let favText = $state('');
  let common = $state<BpmCount[]>([]);
  onMount(() => {
    void ipc.bpmCommon(8).then((c) => (common = c)).catch(() => {});
  });

  function addFavorite(): void {
    const n = Number(favText.replace(',', '.'));
    favText = '';
    if (n >= 30 && n <= 320 && !bpmPref.favorites.includes(Math.round(n * 100) / 100)) toggleFavoriteBpm(n);
  }

  const pct = $derived(Math.round(bpmPref.confidence * 100));
  const suggestions = $derived(common.filter((c) => !bpmPref.favorites.includes(c.bpm)));

  /** Faixas de exemplo (só ilustram a regra; não vêm da biblioteca). */
  const examples = [
    { title: 'Sweet Disposition', bpm: 128, conf: 94 },
    { title: 'Cola', bpm: 124, conf: 91 },
    { title: 'Hypnotized', bpm: 98, conf: 54 },
    { title: 'Rumble', bpm: 131, conf: 47 },
  ];
</script>

<div class="grid">
  <div class="col">
    <Card>
      <Row label={t('settings-analysis-auto')} hint={t('settings-analysis-hint')}>
        <Toggle
          checked={analysis.auto === true}
          label={t('settings-analysis-auto')}
          onchange={(on) => {
            setAutoAnalyze(on);
            if (on) void startAnalysis(undefined, true);
          }}
        />
      </Row>
    </Card>

    <Card title={t('settings-bpm-confidence')} hint={t('settings-bpm-confidence-hint')}>
      <div class="slider">
        <input
          id="bpm-conf"
          type="range"
          min="50"
          max="100"
          step="1"
          aria-label={t('settings-bpm-confidence')}
          value={pct}
          oninput={(e) => setBpmConfidence(e.currentTarget.valueAsNumber / 100)}
        />
        <span class="num big">{pct}%</span>
      </div>
      <div class="scale num"><span>50%</span><span>100%</span></div>
      <Button kind="ghost" disabled={bpmPref.confidence === BPM_BATCH_CONFIDENCE} onclick={() => setBpmConfidence(BPM_BATCH_CONFIDENCE)}>
        {t('settings-bpm-reset')}
      </Button>
    </Card>

    <Card title={t('settings-bpm-favorites')} hint={t('settings-bpm-favorites-hint')}>
      <div class="favs" role="group" aria-label={t('settings-bpm-favorites')}>
        {#each bpmPref.favorites as b (b)}
          <button class="fav on" aria-label="{t('gar-f-remove')}: {b}" onclick={() => toggleFavoriteBpm(b)}>
            <span class="num">{b}</span><Icon name="x" size={11} />
          </button>
        {:else}
          <span class="muted">{t('settings-bpm-favorites-empty')}</span>
        {/each}
        <input
          class="num favinput"
          inputmode="decimal"
          autocomplete="off"
          placeholder="130"
          aria-label={t('settings-bpm-favorites-add')}
          bind:value={favText}
          onkeydown={(e) => e.key === 'Enter' && addFavorite()}
        />
        <Button kind="ghost" disabled={!favText.trim()} onclick={addFavorite}>{t('settings-bpm-favorites-add')}</Button>
      </div>
      {#if suggestions.length}
        <p class="muted small">{t('settings-bpm-favorites-library')}</p>
        <div class="favs">
          {#each suggestions as c (c.bpm)}
            <button class="fav" onclick={() => toggleFavoriteBpm(c.bpm)}>
              <span class="num">+ {c.bpm}</span><span class="dim num">{c.tracks}</span>
            </button>
          {/each}
        </div>
      {/if}
    </Card>
  </div>

  <aside>
    <h2 class="aside-title">{t('settings-limit-title')}</h2>
    <Card>
      <div class="lbl">{t('settings-limit-at', { pct })}</div>
      {#each examples as ex (ex.title)}
        {@const ok = ex.conf >= pct}
        <div class="ex">
          <div>
            <b>{ex.title}</b>
            <div class="state" class:ok>{ok ? t('settings-limit-accepted') : t('settings-limit-asks')}</div>
          </div>
          <span class="num">{ex.bpm} BPM</span>
          <b class="num conf" class:ok>{ex.conf}%</b>
        </div>
      {/each}
      <p class="foot">{t('settings-limit-note')}</p>
    </Card>
  </aside>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    gap: 24px;
    align-items: start;
  }
  @media (max-width: 1100px) {
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .small {
    margin: 12px 0 6px;
    font-size: 12px;
  }
  .slider {
    display: flex;
    align-items: center;
    gap: 20px;
  }
  .slider input {
    flex: 1;
    accent-color: var(--accent);
  }
  .big {
    width: 60px;
    text-align: right;
    font-size: 22px;
    font-weight: 700;
  }
  .scale {
    display: flex;
    justify-content: space-between;
    width: calc(100% - 80px);
    margin: 2px 0 8px;
    color: var(--text-dim);
    font-size: 10.5px;
  }
  .favs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .fav {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .fav.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .fav .dim {
    color: var(--text-dim);
    font-size: 11px;
  }
  .favinput {
    width: 70px;
    height: 28px;
    padding: 0 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font-size: 12.5px;
  }
  .aside-title {
    margin: 0 0 12px;
    font-size: 15px;
    font-weight: 600;
  }
  .lbl {
    margin-bottom: 4px;
    color: var(--text-dim);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
  }
  .ex {
    display: grid;
    grid-template-columns: 1fr 76px 48px;
    align-items: center;
    padding: 12px 0;
    border-bottom: 1px solid var(--border);
    font-size: 12.5px;
  }
  .ex b {
    font-weight: 600;
  }
  .state {
    margin-top: 3px;
    color: var(--warning);
    font-size: 11.5px;
  }
  .state.ok,
  .conf.ok {
    color: var(--success);
  }
  .conf {
    color: var(--warning);
    text-align: right;
  }
  .foot {
    margin: 12px 0 0;
    color: var(--text-dim);
    font-size: 11.5px;
    line-height: 1.5;
  }
</style>
