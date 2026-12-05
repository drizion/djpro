<!-- Refinar o estilo (spec §11.2.8): faixas que já são da família, mas ainda sem estilo. O app propõe, o DJ aceita ou troca. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import GenreModeSwitch from '../components/GenreModeSwitch.svelte';
  import GenrePicker from '../components/GenrePicker.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { findGenre, isFamily, stylesOf, topLevel } from '../genres';
  import { t } from '../i18n';
  import { go } from '../stores/router.svelte';
  import { onHistoryChange, lib, redo, refreshSidebar, undo } from '../stores/library.svelte';
  import { shown } from '../stores/families.svelte';
  import { ACCEPT_ALL, accept, acceptAll, confident, loadQueue, playSample, refine, setFamily, setStyle, stopSample } from '../stores/genreRefine.svelte';
  import { playback } from '../stores/waveform.svelte';

  /** Faixa com a busca de estilo aberta. */
  let picking = $state<number | null>(null);

  onMount(() => {
    void refreshSidebar().then(loadQueue);
    // Ctrl+Z (e qualquer outra mudança no histórico) refaz a fila.
    const off = onHistoryChange(() => void loadQueue());
    return () => {
      off();
      stopSample();
    };
  });

  function onkeydown(e: KeyboardEvent): void {
    if (!(e.ctrlKey || e.metaKey) || e.code !== 'KeyZ') return;
    if (['INPUT', 'TEXTAREA', 'SELECT'].includes((e.target as HTMLElement | null)?.tagName ?? '')) return;
    e.preventDefault();
    void (e.shiftKey ? redo() : undo());
  }

  const queue = $derived(refine.queue);
  const families = $derived(topLevel(lib.genres).filter((g) => isFamily(lib.genres, g.id)));
  const sure = $derived(queue ? confident().length : 0);
  const percent = (v: number): number => Math.round(v * 100);
  const colorOf = (name: string): string => findGenre(lib.genres, name)?.color ?? 'var(--text-dim)';
</script>

<svelte:window {onkeydown} />

<AppShell active="garimpo">
  <div class="wrap">
    <header class="bar">
      <GenreModeSwitch active="refine" />
      {#if queue}
        <span class="sum">{t('refine-count', { count: queue.total })}</span>
      {/if}
      <span class="sp"></span>
      <label class="filter">
        <span>{t('refine-family-filter')}</span>
        <select value={refine.family === null ? '' : String(refine.family)} onchange={(e) => setFamily(e.currentTarget.value === '' ? null : Number(e.currentTarget.value))}>
          <option value="">{t('refine-all')}</option>
          {#each families as f (f.id)}<option value={String(f.id)}>{f.name}</option>{/each}
        </select>
      </label>
      <Button kind="ghost" onclick={() => go('train')}>{t('review-to-train')}</Button>
    </header>

    <div class="scroll">
      <div class="col">
        <div class="head">
          <h1>{t('refine-title')}</h1>
          <p class="intro">{t('refine-sub')}</p>
        </div>

        {#if refine.loading && !queue}
          <p class="msg">{t('review-loading')}</p>
        {:else if queue}
          {#if sure > 0}
            <div class="all">
              <Icon name="sparkle" size={14} />
              <span>{t('refine-accept-all', { count: sure, percent: percent(ACCEPT_ALL) })}</span>
              <span class="sp"></span>
              <Button kind="primary" icon="check" onclick={acceptAll}>{t('refine-accept')}</Button>
            </div>
          {/if}

          <ul class="list">
            {#each queue.items as item (item.row.id)}
              {@const r = item.row}
              {@const g = item.guess}
              <li>
                <button class="play" aria-label={refine.sample === r.id && playback.playing ? t('review-pause') : t('review-play')} onclick={() => playSample(r.id)}>
                  <Icon name={refine.sample === r.id && playback.playing ? 'pause' : 'play'} size={12} />
                </button>
                <span class="mt"><b>{r.title ?? '—'}</b><small>{r.artist ?? ''}</small></span>
                {#if r.bpm != null}<span class="num dim">{r.bpm.toFixed(0)} BPM</span>{/if}
                <span class="fam"><i style:background={r.genre_color ?? 'var(--text-dim)'}></i>{r.genre}</span>
                {#if g && g.has_styles}
                  <span class="guess" title={t('genre-sug-hint', { percent: percent(g.confidence) })}>
                    <i style:background={colorOf(g.genre)}></i>{shown(g.genre)}
                    <span class="num conf">{percent(g.confidence)}%</span>
                  </span>
                  <button class="chip okchip" onclick={() => accept(item)}>
                    <Icon name="check" size={12} stroke={2.5} />{t('refine-accept')}
                  </button>
                {:else}
                  <span class="dim">{t('refine-no-guess')}</span>
                {/if}
                {#if picking === r.id && r.genre_id != null}
                  <GenrePicker
                    genres={stylesOf(lib.genres, r.genre_id)}
                    allowCreate={false}
                    onpick={(name) => ((picking = null), setStyle(item, name))}
                    oncancel={() => (picking = null)}
                  />
                {:else}
                  <button class="chip" onclick={() => (picking = r.id)}>{t('refine-pick')}</button>
                {/if}
              </li>
            {:else}
              <li class="empty">{t('refine-empty')}</li>
            {/each}
          </ul>
          {#if queue.items.length < queue.total}
            <p class="dim more">{t('refine-more', { shown: queue.items.length, total: queue.total })}</p>
          {/if}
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
  .filter {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-dim);
    font-size: 12px;
  }
  .filter select {
    height: 28px;
    padding: 0 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .col {
    width: min(920px, 100%);
    margin: 0 auto;
    padding: 24px 28px 40px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  h1 {
    margin: 0 0 4px;
    font-size: 20px;
    font-weight: 600;
  }
  .intro {
    margin: 0;
    color: var(--text-muted);
  }
  .msg {
    margin: 80px 0;
    text-align: center;
    color: var(--text-dim);
  }
  .all {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
    border-radius: 10px;
    color: var(--accent);
    font-size: 13px;
    font-weight: 600;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    overflow: visible;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    border-top: 1px solid var(--border);
  }
  .list li:first-child {
    border-top: 0;
  }
  .list li.empty {
    justify-content: center;
    padding: 40px;
    color: var(--text-dim);
  }
  .mt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .mt b {
    font-size: 13.5px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mt small {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .dim {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .more {
    margin: 0;
    text-align: center;
  }
  .fam,
  .guess {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 10px;
    border-radius: 999px;
    font-size: 12px;
    white-space: nowrap;
  }
  .fam {
    color: var(--text-muted);
  }
  .guess {
    background: var(--surface-3);
    color: var(--text);
    font-weight: 600;
  }
  .fam i,
  .guess i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .conf {
    color: var(--accent);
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
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
  }
  .chip:hover {
    border-color: var(--accent);
  }
  .chip.okchip {
    color: var(--accent);
  }
</style>
