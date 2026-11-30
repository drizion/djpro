<!-- Garimpo (spec §12): triagem rápida de faixas, uma por vez, quase toda pelo teclado. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import Stars from '../components/Stars.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import WaveformPanel from '../components/library/WaveformPanel.svelte';
  import { fmt, t } from '../i18n';
  import { isFirstBeatKey } from '../shortcuts';
  import { onBpmEvents } from '../ipc';
  import { go } from '../stores/router.svelte';
  import {
    bpmPref,
    bpmRanges,
    lib,
    onBpmDone,
    onBpmProgress,
    refreshSidebar,
    suggestionFor,
    type BpmRange,
  } from '../stores/library.svelte';
  import {
    FILTERS,
    acceptAlternative,
    acceptSuggestion,
    current,
    detectBpm,
    redetectBpm,
    gar,
    jumpBars,
    jumpToPreview,
    jumpToStart,
    leave,
    next,
    nextRow,
    prev,
    setAutoplay,
    setShowMarked,
    setShuffle,
    setBpm,
    setGenre,
    setRating,
    start,
    summarize,
    toggleRemove,
    undoLast,
    type Filter,
  } from '../stores/garimpo.svelte';
  import { addMemoryCue, setFirstBeat, togglePlay } from '../stores/waveform.svelte';

  let newGenre = $state<string | null>(null);
  let input = $state<HTMLInputElement>();
  let bpmRange = $state<BpmRange>('default');

  onMount(() => {
    void refreshSidebar();
    void start();
    let off: (() => void) | undefined;
    // O resultado da análise de BPM chega por evento, como na Biblioteca.
    void onBpmEvents({
      progress: (p) => onBpmProgress(p.done, p.total ?? 0),
      done: (d) => void onBpmDone(d.analyzed, d.failed),
      failed: () => void onBpmDone(0, 0),
    }).then((u) => (off = u));
    return () => {
      off?.();
      leave();
    };
  });

  const row = $derived(current());
  const favorites = $derived(lib.genres.filter((g) => g.favorite).slice(0, 9));
  const suggestion = $derived(row ? suggestionFor(row.id) : undefined);
  /** Confiança abaixo do mínimo dos Ajustes: mostra outros andamentos possíveis. */
  const lowConfidence = $derived(!!suggestion && suggestion.confidence < bpmPref.confidence);
  const alternatives = $derived(
    suggestion?.alternatives_json ? (JSON.parse(suggestion.alternatives_json) as [number, number][]) : [],
  );
  const progress = $derived(gar.queue.length ? (gar.index + 1) / gar.queue.length : 0);
  const summary = $derived(gar.summary ? summarize() : null);

  const RATING_KEYS = ['KeyQ', 'KeyW', 'KeyE', 'KeyR', 'KeyT'];

  function openNewGenre(): void {
    newGenre = '';
    queueMicrotask(() => input?.focus());
  }

  async function commitNewGenre(): Promise<void> {
    const name = newGenre?.trim();
    newGenre = null;
    if (name) await setGenre(name);
  }

  /** Espaço toca/pausa mesmo com um botão em foco: impede o "clique" do botão ao soltar a tecla. */
  function onkeyup(e: KeyboardEvent): void {
    if (!summary && e.code === 'Space' && (e.target as HTMLElement | null)?.tagName !== 'INPUT') e.preventDefault();
  }

  function onkeydown(e: KeyboardEvent): void {
    if (summary) return;
    const typing = (e.target as HTMLElement | null)?.tagName === 'INPUT';
    if (typing) {
      if (e.key === 'Escape') newGenre = null;
      return;
    }
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.code === 'KeyZ') {
      e.preventDefault();
      void undoLast();
      return;
    }
    if (mod || e.altKey) return;

    const digit = /^Digit([0-9])$/.exec(e.code)?.[1];
    if (digit !== undefined && e.shiftKey && Number(digit) <= 5) return void setRating(Number(digit));
    if (digit !== undefined && !e.shiftKey && Number(digit) >= 1) {
      const g = favorites[Number(digit) - 1];
      if (g) void setGenre(g.name);
      return;
    }
    if (isFirstBeatKey(e)) {
      e.preventDefault();
      return void setFirstBeat();
    }
    const star = RATING_KEYS.indexOf(e.code);
    if (star >= 0) return void setRating(star + 1);

    switch (e.code) {
      case 'Enter':
      case 'ArrowDown':
        e.preventDefault();
        return next();
      case 'ArrowUp':
        e.preventDefault();
        return prev();
      case 'ArrowRight':
        e.preventDefault();
        return jumpBars(1);
      case 'ArrowLeft':
        e.preventDefault();
        return jumpBars(-1);
      case 'Space':
        e.preventDefault();
        return void togglePlay();
      case 'Backspace':
        e.preventDefault();
        return void undoLast();
      case 'KeyX':
        return void toggleRemove();
      case 'KeyA':
        return void acceptSuggestion();
      case 'KeyG':
        e.preventDefault();
        return openNewGenre();
      case 'KeyB':
        return void (suggestion ? redetectBpm(bpmRange) : detectBpm(bpmRange));
      case 'KeyD':
        return jumpToPreview();
      case 'KeyC':
        return void addMemoryCue();
      case 'Home':
        return jumpToStart();
    }
  }

  function minutes(ms: number | null): string {
    if (ms == null) return '';
    const s = Math.round(ms / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  }

  const meta = $derived(
    row
      ? [
          row.bpm != null ? `${row.bpm.toFixed(0)} BPM` : null,
          row.key,
          minutes(row.duration_ms),
          row.format.toUpperCase() + (row.format === 'mp3' && row.bitrate ? ` ${row.bitrate}` : ''),
          row.year,
        ]
          .filter(Boolean)
          .join(' · ')
      : '',
  );

  function finish(): void {
    leave();
    go('library');
  }
</script>

<svelte:window {onkeydown} {onkeyup} />

<AppShell active="garimpo">
  <div class="page">
    <header>
      <h1>{t('gar-title')}</h1>
      <label class="filter">
        {t('gar-filter')}
        <select value={gar.filter} onchange={(e) => start(e.currentTarget.value as Filter)}>
          {#each FILTERS as f (f)}<option value={f}>{t(`gar-filter-${f}`)}</option>{/each}
        </select>
      </label>
      <label class="auto">
        <input type="checkbox" checked={gar.autoplay} onchange={(e) => setAutoplay(e.currentTarget.checked)} />
        {t('gar-autoplay')}
      </label>
      <label class="auto" title={t('gar-shuffle-hint')}>
        <input type="checkbox" checked={gar.shuffle} onchange={(e) => setShuffle(e.currentTarget.checked)} />
        {t('gar-shuffle')}
      </label>
      <label class="auto">
        <input type="checkbox" checked={gar.showMarked} onchange={(e) => setShowMarked(e.currentTarget.checked)} />
        {t('gar-show-marked')}
      </label>
      <span class="count num">{gar.queue.length ? gar.index + 1 : 0} / {gar.queue.length}</span>
      <progress max="1" value={progress}></progress>
      <Button kind="ghost" onclick={() => (gar.summary = true)}>{t('gar-finish')}</Button>
    </header>

    {#if gar.loading}
      <p class="msg">{t('gar-loading')}</p>
    {:else if !row}
      <p class="msg">{t('gar-empty')}</p>
    {:else}
      <div class="stage">
        <div class="card">
          <div class="cover" style:--g={row.genre_color ?? 'var(--surface-3)'}>
            <Icon name="music" size={72} />
            {#if row.review}<span class="flag"><Icon name="trash" size={14} /> {t('gar-marked')}</span>{/if}
          </div>
          <h2>{row.artist ? `${row.artist} — ` : ''}{row.title ?? row.rel_path.split('/').pop()}</h2>
          <p class="meta num">{meta}</p>
          {#if row.genre}<p class="genre"><i style:background={row.genre_color ?? 'var(--text-dim)'}></i>{row.genre}</p>{/if}
        </div>
        <aside class="next">
          {#if nextRow()}
            <span class="label">{t('gar-next')}</span>
            <strong>{nextRow()?.title ?? nextRow()?.rel_path.split('/').pop()}</strong>
            <span class="muted">{nextRow()?.artist ?? ''}</span>
          {/if}
        </aside>
      </div>

      <WaveformPanel {row} keys={false} />

      <div class="rating">
        <Stars size={30} value={row.rating} onchange={(n) => setRating(n)} />
        <span class="hint">{t('gar-rating-hint')}</span>
      </div>

      <div class="bpmrow">
        <span class="label">{t('field-bpm')}</span>
        {#key row.id + ':' + (row.bpm ?? '')}
          <input
            class="num"
            inputmode="decimal"
            autocomplete="off"
            value={row.bpm != null ? row.bpm.toFixed(2) : ''}
            placeholder={t('gar-bpm-placeholder')}
            aria-label={t('field-bpm')}
            onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
            onblur={(e) => setBpm(e.currentTarget.value)}
          />
        {/key}
        {#if lib.bpmJob}
          <span class="detecting" role="status"><i class="spin"></i>{t('gar-bpm-detecting')}</span>
        {:else}
          <select bind:value={bpmRange} aria-label={t('bpm-range')} title={t('bpm-range')}>
            {#each Object.keys(bpmRanges) as r (r)}<option value={r}>{t(`bpm-range-${r}`)}</option>{/each}
          </select>
          {#if suggestion}
            <span title={t('gar-bpm-redetect-hint')}><Button kind="outline" icon="reset" onclick={() => redetectBpm(bpmRange)}>{t('gar-bpm-redetect')}</Button></span>
          {:else}
            <Button kind="outline" icon="waveform" onclick={() => detectBpm(bpmRange)}>{t('gar-bpm-detect')}</Button>
          {/if}
          <kbd>B</kbd>
        {/if}
        {#if suggestion}
          <span class="sug">
            <Icon name="sparkle" size={14} /> {t('gar-suggestion')}
            <button onclick={acceptSuggestion}>{Number(suggestion.value_json).toFixed(0)} BPM · {Math.round(suggestion.confidence * 100)}%</button>
            <kbd>A</kbd>
          </span>
          {#if lowConfidence && alternatives.length}
            <span class="sug alts">
              {t('gar-bpm-alternatives')}
              {#each alternatives as alt (alt[0])}
                <button onclick={() => acceptAlternative(alt[0])}>{alt[0].toFixed(0)} BPM</button>
              {/each}
            </span>
          {/if}
        {/if}
      </div>

      <div class="favs">
        <span class="label">{t('gar-favorites')}</span>
        {#each favorites as g, i (g.id)}
          <button class:on={row.genre === g.name} onclick={() => setGenre(g.name)}>
            <kbd>{i + 1}</kbd><i style:background={g.color}></i>{g.name}
          </button>
        {/each}
        {#if newGenre === null}
          <button class="plus" onclick={openNewGenre}><kbd>G</kbd>+ {t('gar-new-genre')}</button>
        {:else}
          <input
            bind:this={input}
            bind:value={newGenre}
            list="gar-genres"
            placeholder={t('gar-genre-placeholder')}
            onkeydown={(e) => e.key === 'Enter' && commitNewGenre()}
            onblur={() => (newGenre = null)}
          />
          <datalist id="gar-genres">
            {#each lib.genres as g (g.id)}<option value={g.name}></option>{/each}
          </datalist>
        {/if}
      </div>

      <div class="actions">
        <Button kind="ghost" icon="undo" onclick={undoLast}>{t('gar-undo')}</Button>
        <Button kind="ghost" icon="trash" onclick={toggleRemove}>{row.review ? t('gar-unmark') : t('gar-mark')}</Button>
        <Button kind="ghost" onclick={next}>{t('gar-skip')}</Button>
        <Button kind="primary" icon="check" onclick={next}>{t('gar-next-button')}</Button>
      </div>
      <p class="keys">{t('gar-keys')}</p>
    {/if}

    {#if summary}
      <div class="backdrop" role="presentation">
        <div class="dialog" role="dialog" aria-modal="true" aria-label={t('gar-summary')}>
          <h2>{t('gar-summary')}</h2>
          <div class="grid">
            <div><strong class="num">{summary.visited}</strong><span>{t('gar-sum-visited')}</span></div>
            <div><strong class="num">{summary.genres}</strong><span>{t('gar-sum-genres')}</span></div>
            <div><strong class="num">{summary.rated}</strong><span>{t('gar-sum-rated')}</span></div>
            <div><strong class="num">{summary.removed}</strong><span>{t('gar-sum-removed')}</span></div>
            <div><strong class="num">{fmt.duration(summary.seconds)}</strong><span>{t('gar-sum-time')}</span></div>
            <div><strong class="num">{summary.perTrack}s</strong><span>{t('gar-sum-per-track')}</span></div>
          </div>
          {#if summary.byGenre.length}
            <h3>{t('gar-sum-by-genre')}</h3>
            <ul>{#each summary.byGenre as [g, n] (g)}<li><span>{g}</span><b class="num">{n}</b></li>{/each}</ul>
          {/if}
          {#if summary.rated}
            <h3>{t('gar-sum-by-stars')}</h3>
            <ul class="stars">
              {#each summary.byStars.slice(1) as n, i (i)}<li><span>{'★'.repeat(i + 1)}</span><b class="num">{n}</b></li>{/each}
            </ul>
          {/if}
          <footer>
            <Button kind="ghost" onclick={() => (gar.summary = false)}>{t('gar-continue')}</Button>
            <Button kind="primary" onclick={finish}>{t('gar-back-library')}</Button>
          </footer>
        </div>
      </div>
    {/if}
  </div>
</AppShell>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 14px;
    height: 100%;
    overflow-y: auto;
    /* A página ocupa a largura toda (a barra de rolagem fica na borda da janela) e o conteúdo
       fica centralizado em até 1080 px. */
    padding: 14px max(28px, calc((100% - 1080px) / 2 + 28px)) 20px;
  }
  /* Em janela baixa a página rola; os blocos não podem ser espremidos uns sobre os outros. */
  .page > :global(*) {
    flex-shrink: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  h1 {
    margin: 0;
    font-size: 16px;
  }
  .filter,
  .auto {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
    font-size: 12px;
  }
  .filter select {
    height: 26px;
    padding: 0 6px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12px;
  }
  .auto input {
    accent-color: var(--accent);
  }
  .count {
    margin-left: auto;
    color: var(--text-muted);
    font-size: 12.5px;
  }
  header progress {
    width: 160px;
    height: 6px;
    accent-color: var(--accent);
  }
  .msg {
    margin: 100px 0;
    text-align: center;
    color: var(--text-dim);
  }
  .stage {
    display: grid;
    grid-template-columns: 1fr 180px;
    gap: 20px;
    align-items: center;
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    text-align: center;
  }
  .cover {
    position: relative;
    display: grid;
    place-items: center;
    width: 220px;
    height: 220px;
    border-radius: 14px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--g) 70%, var(--bg)), var(--surface-2));
    color: color-mix(in srgb, var(--g) 40%, white);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.4);
  }
  .flag {
    position: absolute;
    top: 8px;
    right: 8px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--danger);
    color: white;
    font-size: 11px;
    font-weight: 600;
  }
  h2 {
    margin: 8px 0 0;
    font-size: 20px;
  }
  .meta {
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
  }
  .genre {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-size: 12.5px;
  }
  .genre i,
  .favs i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .next {
    display: flex;
    flex-direction: column;
    gap: 4px;
    opacity: 0.7;
    font-size: 12px;
  }
  .label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .muted {
    color: var(--text-muted);
  }
  .rating {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 14px;
  }
  .hint {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .bpmrow {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 10px;
    font-size: 12.5px;
  }
  .bpmrow .label {
    color: var(--text-dim);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
  }
  .bpmrow input {
    width: 84px;
    height: 28px;
    padding: 0 8px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font-size: 12.5px;
    user-select: text;
  }
  .bpmrow input:focus {
    outline: none;
    border-color: var(--accent);
  }
  .bpmrow select {
    height: 28px;
    padding: 0 6px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
  }
  .detecting {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
  }
  .spin {
    width: 12px;
    height: 12px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: gar-spin 0.8s linear infinite;
  }
  @keyframes gar-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation-duration: 3s;
    }
  }
  .sug {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--accent);
    font-size: 12.5px;
  }
  .sug button {
    padding: 3px 12px;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    border: 1px solid var(--accent);
    border-radius: 999px;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }
  .favs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .favs button {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font-size: 12.5px;
    cursor: pointer;
  }
  .favs button:hover,
  .favs button.on {
    border-color: var(--accent);
  }
  .favs button.on {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .favs input {
    height: 30px;
    padding: 0 12px;
    background: var(--bg);
    border: 1px solid var(--accent);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    outline: none;
  }
  kbd {
    padding: 0 5px;
    background: var(--surface-3);
    border-radius: 4px;
    color: var(--text-dim);
    font: 10.5px var(--font-mono);
  }
  .actions {
    display: flex;
    justify-content: center;
    gap: 10px;
  }
  .keys {
    margin: 0;
    text-align: center;
    color: var(--text-dim);
    font-size: 11px;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.6);
    z-index: 40;
  }
  .dialog {
    width: 460px;
    padding: 22px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.6);
  }
  .dialog h2 {
    margin: 0 0 14px;
    font-size: 16px;
  }
  .dialog h3 {
    margin: 14px 0 6px;
    font-size: 10.5px;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
  }
  .grid div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px;
    background: var(--surface-2);
    border-radius: var(--radius-md);
  }
  .grid strong {
    font-size: 20px;
  }
  .grid span {
    font-size: 11px;
    color: var(--text-muted);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12.5px;
  }
  li {
    display: flex;
    justify-content: space-between;
    padding: 3px 0;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  }
  .stars span {
    color: var(--warning);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
