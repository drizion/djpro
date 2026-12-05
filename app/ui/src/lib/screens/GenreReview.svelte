<!-- Revisar gêneros (spec §11.2.4): a biblioteca agrupada pelo gênero atual, com divergências e amostras. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import GenreModeSwitch from '../components/GenreModeSwitch.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { t } from '../i18n';
  import { go } from '../stores/router.svelte';
  import { onHistoryChange, redo, refreshSidebar, undo } from '../stores/library.svelte';
  import {
    PRECHECK,
    confirmAgree,
    confirmAll,
    loadOverview,
    pickedIn,
    playSample,
    reload,
    review,
    setPicked,
    stopSample,
    swap,
    toggleGroup,
  } from '../stores/genreReview.svelte';
  import { playback } from '../stores/waveform.svelte';

  /** Clusters com a lista de amostras aberta (chave = gênero sugerido). */
  let sampling = $state<Record<string, boolean>>({});

  onMount(() => {
    void refreshSidebar();
    void loadOverview();
    // Ctrl+Z (e qualquer outra mudança no histórico) refaz os números e o grupo aberto.
    const off = onHistoryChange(() => void reload());
    return () => {
      off();
      stopSample();
    };
  });

  /** Ctrl+Z / Ctrl+Shift+Z desfazem e refazem as decisões, como nas outras telas. */
  function onkeydown(e: KeyboardEvent): void {
    if (!(e.ctrlKey || e.metaKey) || e.code !== 'KeyZ') return;
    if (['INPUT', 'TEXTAREA', 'SELECT'].includes((e.target as HTMLElement | null)?.tagName ?? '') && (e.target as HTMLInputElement).type !== 'checkbox') return;
    e.preventDefault();
    void (e.shiftKey ? redo() : undo());
  }

  const overview = $derived(review.overview);
  const percent = (v: number): number => Math.round(v * 100);
  const toggleSamples = (genre: string): void => {
    sampling[genre] = !sampling[genre];
    if (!sampling[genre]) stopSample();
  };
</script>

<svelte:window {onkeydown} />

<AppShell active="garimpo">
  <div class="wrap">
    <header class="bar">
      <GenreModeSwitch active="review" />
      {#if overview}
        <span class="sum">{t('review-summary', { unconfirmed: overview.unconfirmed, divergent: overview.divergent })}</span>
      {/if}
      <span class="sp"></span>
      <Button kind="ghost" onclick={() => go('train')}>{t('review-to-train')}</Button>
    </header>

    <div class="scroll">
      <div class="col">
        <p class="intro">{t('review-intro')}</p>

        {#if review.loading && !overview}
          <p class="msg">{t('review-loading')}</p>
        {:else if overview}
          {#if !overview.model_ready}
            <p class="note"><Icon name="alert" size={14} />{t('review-no-model')}</p>
          {/if}

          {#each overview.groups as g (g.id)}
            {@const open = review.open === g.id}
            <section class="group" class:open>
              <button class="ghead" aria-expanded={open} aria-label="{open ? t('review-close') : t('review-open')}: {g.name}" onclick={() => toggleGroup(g.id)}>
                <span class="chev" class:down={open}><Icon name="chevron" size={14} /></span>
                <i style:background={g.color}></i>
                <b>{g.name}</b>
                {#if g.favorite}<span class="fav" title={t('genres-favorite')} aria-label={t('genres-favorite')}>★</span>{/if}
                <span class="meta">{t('review-group-meta', { total: g.total, unconfirmed: g.unconfirmed })}</span>
                {#if overview.model_ready}
                  {#if g.accuracy != null}
                    {@const pct = Math.round(g.accuracy * 100)}
                    <span
                      class="acc num"
                      class:good={pct >= 85}
                      class:mid={pct >= 70 && pct < 85}
                      class:low={pct < 70}
                      title={t('review-accuracy-hint', { count: g.checked, genre: g.name, percent: pct })}
                    >{t('review-accuracy', { percent: pct })}</span>
                  {:else}
                    <span class="acc none" title={t('review-accuracy-none-hint')}>{t('review-accuracy-none')}</span>
                  {/if}
                {/if}
                {#if g.divergent > 0}
                  <span class="div"><Icon name="sparkle" size={12} />{t('review-group-diverge', { count: g.divergent })}</span>
                {/if}
              </button>

              {#if open}
                <div class="gbody">
                  {#if review.detailLoading && !review.detail}
                    <p class="msg small">{t('review-loading')}</p>
                  {:else if review.detail}
                    {@const d = review.detail}
                    <div class="gtop">
                      <span class="dim">{t('review-all-ok-hint')}</span>
                      <Button kind="outline" icon="check" onclick={confirmAll}>{t('review-all-ok')}</Button>
                    </div>

                    {#each d.clusters as c (c.genre)}
                      {@const picked = pickedIn(c)}
                      <div class="cluster">
                        <div class="chead">
                          <span class="seem"><Icon name="sparkle" size={13} /><i style:background={c.color ?? 'var(--text-dim)'}></i>{t('review-seem', { count: c.count, genre: c.genre })}</span>
                          <span class="dim">{t('review-avg', { percent: percent(c.avg_confidence) })}</span>
                          <span class="sp"></span>
                          <button class="chip small" aria-expanded={!!sampling[c.genre]} onclick={() => toggleSamples(c.genre)}>
                            <Icon name="headphones" size={12} />{sampling[c.genre] ? t('review-listen-close') : t('review-listen')}
                          </button>
                          <button class="chip small okchip" disabled={!picked.length} onclick={() => swap(c)}>
                            {t('review-swap', { count: picked.length, genre: c.genre })}
                          </button>
                        </div>

                        {#if sampling[c.genre]}
                          <div class="tools">
                            <span class="dim">{t('review-pick-hint', { percent: percent(PRECHECK) })}</span>
                            <button class="link" onclick={() => setPicked(c.members.map((m) => m.id), true)}>{t('review-pick-all')}</button>
                            <button class="link" onclick={() => setPicked(c.members.map((m) => m.id), false)}>{t('review-pick-none')}</button>
                          </div>
                          <ul class="members">
                            {#each c.members as m (m.id)}
                              <li>
                                <input type="checkbox" checked={!!review.picked[m.id]} onchange={(e) => setPicked([m.id], e.currentTarget.checked)} aria-label={m.title ?? String(m.id)} />
                                <button class="play" aria-label={review.sample === m.id && playback.playing ? t('review-pause') : t('review-play')} onclick={() => playSample(m.id)}>
                                  <Icon name={review.sample === m.id && playback.playing ? 'pause' : 'play'} size={12} />
                                </button>
                                <span class="mt"><b>{m.title ?? '—'}</b><small>{m.artist ?? ''}</small></span>
                                {#if m.bpm != null}<span class="num dim">{m.bpm.toFixed(0)} BPM</span>{/if}
                                <span class="num conf">{percent(m.confidence)}%</span>
                              </li>
                            {/each}
                          </ul>
                        {/if}
                      </div>
                    {/each}

                    {#if d.agree.length}
                      <div class="cluster agree">
                        <div class="chead">
                          <span class="seem ok"><Icon name="check" size={13} stroke={2.4} />{t('review-agree', { count: d.agree.length })}</span>
                          <span class="dim">{t('review-agree-hint')}</span>
                          <span class="sp"></span>
                          <button class="chip small okchip" onclick={confirmAgree}>{t('review-confirm-agree')}</button>
                        </div>
                      </div>
                    {/if}

                    {#if d.unanalyzed}
                      <p class="dim pad">{t('review-unanalyzed', { count: d.unanalyzed })}</p>
                    {/if}
                  {/if}
                </div>
              {/if}
            </section>
          {:else}
            <p class="msg">{t('review-empty')}</p>
          {/each}
        {/if}
      </div>
    </div>
  </div>
</AppShell>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 52px;
    padding: 0 24px;
    border-bottom: 1px solid var(--border);
  }
  .sum {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .sp {
    flex: 1;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .col {
    width: min(860px, 100%);
    margin: 0 auto;
    padding: 24px 28px 40px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .intro {
    margin: 0 0 4px;
    color: var(--text-muted);
  }
  .msg {
    margin: 80px 0;
    text-align: center;
    color: var(--text-dim);
  }
  .msg.small {
    margin: 24px 0;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 10px 14px;
    border-radius: var(--radius-md);
    background: color-mix(in srgb, var(--warning) 12%, transparent);
    color: var(--warning);
    font-size: 12.5px;
  }
  .group {
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .group.open {
    border-color: color-mix(in srgb, var(--accent) 50%, var(--border));
  }
  .ghead {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 18px;
    background: none;
    border: 0;
    border-radius: 12px;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ghead:hover {
    background: var(--surface-2);
  }
  .ghead i {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .ghead b {
    font-size: 15px;
  }
  .acc {
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--border);
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
  }
  .acc.good {
    color: var(--success);
    border-color: color-mix(in srgb, var(--success) 45%, transparent);
  }
  .acc.mid {
    color: var(--warning);
    border-color: color-mix(in srgb, var(--warning) 45%, transparent);
  }
  .acc.low {
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 45%, transparent);
  }
  .acc.none {
    color: var(--text-dim);
    font-weight: 500;
  }
  .fav {
    color: var(--accent);
    font-size: 13px;
    line-height: 1;
  }
  .chev {
    display: grid;
    color: var(--text-dim);
    transition: transform 120ms;
  }
  .chev.down {
    transform: rotate(90deg);
  }
  .meta {
    color: var(--text-dim);
    font-size: 12.5px;
  }
  .div {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 600;
  }
  .gbody {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 4px 18px 16px;
  }
  .gtop {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .cluster {
    padding: 12px 14px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .chead {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
  .seem {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--accent);
    font-weight: 600;
  }
  .seem i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .seem.ok {
    color: var(--success);
  }
  .dim {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .pad {
    margin: 0;
    padding: 0 4px;
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 12px 0 6px;
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .members {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 320px;
    overflow-y: auto;
  }
  .members li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 2px;
    border-top: 1px solid var(--border);
  }
  .members input {
    accent-color: var(--accent);
  }
  .mt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .mt b {
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mt small {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .conf {
    min-width: 40px;
    text-align: right;
    color: var(--accent);
    font-size: 12px;
    font-weight: 700;
  }
  .play {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 50%;
    color: var(--text);
    cursor: pointer;
  }
  .play:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 12px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
  }
  .chip:hover:not(:disabled) {
    border-color: var(--accent);
  }
  .chip:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .chip.okchip {
    color: var(--accent);
  }
</style>
