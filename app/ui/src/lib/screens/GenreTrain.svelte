<!-- Treinar gênero (spec §11.2.3): o app escolhe a próxima faixa para ensinar e o DJ decide. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import GenreModeSwitch from '../components/GenreModeSwitch.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import WaveformPanel from '../components/library/WaveformPanel.svelte';
  import { t } from '../i18n';
  import { go } from '../stores/router.svelte';
  import { lib, refreshSidebar } from '../stores/library.svelte';
  import {
    acceptGuess,
    chooseGenre,
    current,
    forgetGenre,
    gain,
    keepCurrent,
    leave,
    loadStatus,
    markBroad,
    previewTrack,
    refreshModel,
    setAutoplay,
    skip,
    startBatch,
    train,
    undoLast,
    untrainLast,
  } from '../stores/genreTrain.svelte';
  import { togglePlay } from '../stores/waveform.svelte';

  let newGenre = $state<string | null>(null);
  let input = $state<HTMLInputElement>();

  const item = $derived(current());
  const row = $derived(item?.row);
  const guess = $derived(train.card?.guess ?? item?.guess ?? null);
  const favorites = $derived(lib.genres.filter((g) => g.favorite).slice(0, 9));
  const status = $derived(train.status);
  const percent = (v: number): number => Math.round(v * 100);
  const delta = $derived(gain());
  const colorOf = (name: string): string => lib.genres.find((g) => g.name.toLowerCase() === name.toLowerCase())?.color ?? 'var(--text-dim)';

  onMount(() => {
    void refreshSidebar();
    void loadStatus();
    void startBatch(null);
    return leave;
  });

  function openNewGenre(): void {
    newGenre = '';
    queueMicrotask(() => input?.focus());
  }

  async function commitNewGenre(): Promise<void> {
    const name = newGenre?.trim();
    newGenre = null;
    if (name) await chooseGenre(name);
  }

  function onkeyup(e: KeyboardEvent): void {
    if (e.code === 'Space' && (e.target as HTMLElement | null)?.tagName !== 'INPUT') e.preventDefault();
  }

  function onkeydown(e: KeyboardEvent): void {
    const typing = ['INPUT', 'SELECT', 'TEXTAREA'].includes((e.target as HTMLElement | null)?.tagName ?? '');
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
    if (mod || e.altKey || e.shiftKey || train.done || !row) return;

    const digit = /^Digit([1-9])$/.exec(e.code)?.[1];
    if (digit !== undefined) {
      const g = favorites[Number(digit) - 1];
      if (g) void chooseGenre(g.name);
      return;
    }
    switch (e.code) {
      case 'Enter':
        e.preventDefault();
        return void acceptGuess();
      case 'KeyC':
        return void keepCurrent();
      case 'KeyA':
        return void markBroad();
      case 'KeyS':
        return skip();
      case 'KeyG':
        e.preventDefault();
        return openNewGenre();
      case 'Space':
        e.preventDefault();
        return void togglePlay();
      case 'Backspace':
        e.preventDefault();
        return void undoLast();
    }
  }

  const minutes = (ms: number | null): string => {
    if (ms == null) return '';
    const s = Math.round(ms / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  };

  const meta = $derived(
    row ? [row.bpm != null ? `${row.bpm.toFixed(0)} BPM` : null, row.key, minutes(row.duration_ms), row.format.toUpperCase(), row.year].filter(Boolean).join(' · ') : '',
  );

  const counted = $derived(train.items.length ? Math.min(train.index + (train.done ? 1 : 0), train.items.length) : 0);
  const progress = $derived(train.items.length ? (train.done ? 1 : (train.index + 1) / train.items.length) : 0);
</script>

<svelte:window {onkeydown} {onkeyup} />

<AppShell active="garimpo">
  <div class="wrap">
    <div class="main">
      <header class="bar">
        <GenreModeSwitch active="train" />
        {#if train.focus}
          <span class="focus">
            {t('train-focus-on', { a: train.focus[0], b: train.focus[1] })}
            <button class="link" onclick={() => startBatch(null)}>{t('train-focus-clear')}</button>
          </span>
        {/if}
        <label class="auto">
          <input type="checkbox" checked={train.autoplay} onchange={(e) => setAutoplay(e.currentTarget.checked)} />
          {t('train-autoplay')}
        </label>
        <span class="count num">{t('train-progress', { done: counted, total: train.items.length })}</span>
        <progress max="1" value={progress}></progress>
      </header>

      <div class="scroll">
        {#if train.loading}
          <p class="msg">{t('train-loading')}</p>
        {:else if train.done}
          <div class="col">
            <section class="summary" aria-label={t('train-batch-done')}>
              <Icon name="check" size={28} stroke={2.2} />
              <h2>{t('train-batch-done')}</h2>
              <p>{t('train-batch-taught', { count: train.decided })}</p>
              {#if train.refreshing}
                <p class="dim">{t('train-refreshing')}</p>
              {:else if status?.ready}
                <p class="acc num">{percent(status.accuracy)}%</p>
                {#if delta !== null}
                  <p class="gain" class:down={delta < 0}>
                    {delta === 0 ? t('train-gain-zero') : delta > 0 ? t('train-gain-up', { points: delta }) : t('train-gain-down', { points: -delta })}
                  </p>
                {/if}
              {/if}
              <div class="actions">
                <Button kind="ghost" onclick={() => go('review')}>{t('mode-revisar')}</Button>
                <Button kind="primary" icon="check" onclick={() => startBatch()}>{t('train-next-batch')}</Button>
              </div>
            </section>
          </div>
        {:else if !row}
          <div class="col">
            <section class="summary" aria-label={t('train-empty-title')}>
              <Icon name="sparkle" size={28} />
              <h2>{t('train-empty-title')}</h2>
              <p>
                {#if !status?.ready}{t('train-empty-no-model')}
                {:else if train.skipped.length}{t('train-empty-skipped')}
                {:else}{t('train-empty-done')}{/if}
              </p>
              <div class="actions">
                {#if train.skipped.length}
                  <Button kind="ghost" onclick={() => ((train.skipped = []), startBatch())}>{t('train-empty-retry')}</Button>
                {/if}
                <Button kind="primary" onclick={() => go('garimpo')}>{t('mode-garimpar')}</Button>
              </div>
            </section>
          </div>
        {:else}
          <div class="col">
            <div class="track">
              <div class="cover" style:--g={row.genre_color ?? 'var(--surface-3)'}><Icon name="music" size={30} /></div>
              <div class="ident">
                <h2>{row.title ?? row.rel_path.split('/').pop()}</h2>
                {#if row.artist}<p class="artist">{row.artist}</p>{/if}
                <p class="meta num">{meta}</p>
              </div>
              {#if item}<span class="why {item.why}" title={t(`train-why-${item.why}`)}><Icon name="sparkle" size={13} />{t(`train-why-${item.why}`)}</span>{/if}
            </div>

            <WaveformPanel {row} keys={false} />

            <section class="classify">
              <div class="line">
                <span class="label">{t('train-current')}</span>
                <div class="content">
                  {#if row.genre}
                    <span class="chip on static"><i style:background={row.genre_color ?? 'var(--text-dim)'}></i>{row.genre}</span>
                    <span class="gstate" class:dbt={row.genre_state === 'doubtful'} title={t(`genre-state-${row.genre_state}-hint`)}>{t(`genre-state-${row.genre_state}`)}</span>
                  {:else}
                    <span class="dim">{t('field-genre')}: —</span>
                  {/if}
                </div>
              </div>

              <div class="line">
                <span class="label">{t('train-guess')}</span>
                <div class="content col2">
                  {#if guess}
                    <div class="guessrow">
                      <span class="guess"><Icon name="sparkle" size={14} /><i style:background={colorOf(guess.genre)}></i><b>{guess.genre}</b><span class="num conf">{percent(guess.confidence)}%</span></span>
                      <button class="chip small okchip" onclick={acceptGuess}><Icon name="check" size={12} stroke={2.5} />{t('train-accept')} <kbd>Enter</kbd></button>
                      {#if row.genre && row.genre.toLowerCase() !== guess.genre.toLowerCase()}
                        <button class="chip small" onclick={keepCurrent}>{t('train-keep')} <kbd>C</kbd></button>
                      {/if}
                    </div>
                    {#if guess.alternatives.length}
                      <div class="alts">
                        <span class="label">{t('train-alternatives')}</span>
                        {#each guess.alternatives as [name, conf] (name)}
                          <button class="chip small" onclick={() => chooseGenre(name)}><i style:background={colorOf(name)}></i>{name}<span class="num dim">{percent(conf)}%</span></button>
                        {/each}
                      </div>
                    {/if}
                  {:else}
                    <span class="dim">{t('train-guess-none')}</span>
                    {#if row.genre}
                      <button class="chip small okchip" onclick={keepCurrent}><Icon name="check" size={12} stroke={2.5} />{t('train-keep')} <kbd>Enter</kbd></button>
                    {/if}
                  {/if}
                </div>
              </div>

              <div class="line">
                <span class="label">{t('train-pick')}</span>
                <div class="content wrap-chips">
                  {#each favorites as g, i (g.id)}
                    <button class="chip" class:on={row.genre === g.name} onclick={() => chooseGenre(g.name)}><kbd>{i + 1}</kbd><i style:background={g.color}></i>{g.name}</button>
                  {/each}
                  {#if newGenre === null}
                    <button class="chip plus" onclick={openNewGenre}>+ {t('gar-new-genre')} <kbd>G</kbd></button>
                  {:else}
                    <input
                      class="newgenre"
                      bind:this={input}
                      bind:value={newGenre}
                      list="train-genres"
                      autocomplete="off"
                      placeholder={t('gar-genre-placeholder')}
                      onkeydown={(e) => e.key === 'Enter' && commitNewGenre()}
                      onblur={() => (newGenre = null)}
                    />
                    <datalist id="train-genres">
                      {#each lib.genres as g (g.id)}<option value={g.name}></option>{/each}
                    </datalist>
                  {/if}
                </div>
              </div>
            </section>

            <section class="why-card" aria-label={t('train-neighbors')}>
              <div class="whead">
                <span class="label">{t('train-neighbors')}</span>
                <span class="dim">{t('train-neighbors-hint')}</span>
              </div>
              {#if train.card?.neighbors.length}
                <ul>
                  {#each train.card.neighbors as n (n.id)}
                    <li>
                      <button class="play" aria-label={t('review-play')} onclick={() => previewTrack(n.id)}>
                        <Icon name={train.previewing === n.id ? 'pause' : 'play'} size={13} />
                      </button>
                      <span class="nt"><b>{n.title ?? '—'}</b><small>{n.artist ?? ''}</small></span>
                      {#if n.genre}<span class="chip small static"><i style:background={n.genre_color ?? 'var(--text-dim)'}></i>{n.genre}</span>{/if}
                      <span class="num dim">{t('train-similar', { percent: percent(n.similarity) })}</span>
                    </li>
                  {/each}
                </ul>
              {:else if train.card}
                <p class="dim">{t('train-neighbors-none')}</p>
              {/if}
            </section>

            <div class="actions">
              <Button kind="ghost" icon="undo" onclick={undoLast}>{t('train-undo')}</Button>
              <span class="tip" title={t('train-broad-hint')}><Button kind="ghost" onclick={markBroad}>{t('train-broad')} <kbd>A</kbd></Button></span>
              <span class="tip" title={t('train-skip-hint')}><Button kind="ghost" onclick={skip}>{t('train-skip')} <kbd>S</kbd></Button></span>
            </div>
            <p class="keys">{t('train-keys')}</p>
          </div>
        {/if}
      </div>
    </div>

    <!-- Painel do modelo: o reforço visível (spec §11.2.3) -->
    <aside class="side" aria-label={t('train-model')}>
      <div class="box">
        <h3>{t('train-model')}</h3>
        <div class="accrow" title={t('train-accuracy-hint')}>
          <span class="label">{t('train-accuracy')}</span>
          {#if status?.ready}
            <strong class="num">{percent(status.accuracy)}%</strong>
          {:else}
            <span class="dim">{t('train-accuracy-none')}</span>
          {/if}
        </div>
        {#if status}<p class="dim">{t('train-learned', { count: status.learned })}</p>{/if}
        <div class="btns">
          <button class="chip small" disabled={train.refreshing} onclick={refreshModel}><Icon name="reset" size={12} />{train.refreshing ? t('train-refreshing') : t('train-refresh')}</button>
          <button class="chip small" disabled={train.last == null} title={t('train-untrain-hint')} onclick={untrainLast}>{t('train-untrain')}</button>
        </div>
      </div>

      {#if status?.confusions.length}
        <div class="box">
          <h3>{t('train-confusions')}</h3>
          <ul class="conf">
            {#each status.confusions as c (c.a + c.b)}
              <li>
                <span class="pair"><span>{t('train-confusion-row', { a: c.a, b: c.b })}</span><small class="dim">{t('train-confusion-tracks', { count: c.tracks })}</small></span>
                <button class="link" onclick={() => startBatch([c.a, c.b])}>{t('train-focus')}</button>
              </li>
            {/each}
          </ul>
        </div>
      {/if}

      <div class="box grow">
        <h3>{t('train-genres')}</h3>
        <ul class="genres">
          {#each status?.genres ?? [] as g (g.id)}
            <li>
              <i style:background={g.color}></i>
              <span class="gn">{g.name}</span>
              <span class="num cnt" title={t('train-genre-count', { count: g.confirmed })}>{g.confirmed}</span>
              <span class="badge" class:ok={g.suggestable}>
                {g.suggestable ? t('train-genre-ready') : t('train-genre-needs', { count: Math.max(0, (status?.min_per_genre ?? 3) - g.confirmed) })}
              </span>
              <button class="x" disabled={g.confirmed === 0} title={t('train-forget-hint')} aria-label="{t('train-forget')}: {g.name}" onclick={() => forgetGenre(g.id)}>
                <Icon name="reset" size={12} />
              </button>
            </li>
          {/each}
        </ul>
      </div>
    </aside>
  </div>
</AppShell>

<style>
  .wrap {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 12px;
    min-height: 52px;
    padding: 6px 24px;
    border-bottom: 1px solid var(--border);
  }
  .auto {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--text-dim);
    font-size: 12.5px;
  }
  .focus {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 2px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
    font-size: 12px;
    font-weight: 600;
  }
  .count {
    margin-left: auto;
    flex: none;
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
  }
  .bar progress {
    flex: 0 1 140px;
    min-width: 40px;
    height: 6px;
    accent-color: var(--accent);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .msg {
    margin: 100px 0;
    text-align: center;
    color: var(--text-dim);
  }
  .col {
    width: min(760px, 100%);
    margin: 0 auto;
    padding: 24px 28px 28px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .col > :global(*) {
    flex-shrink: 0;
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

  .track {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .cover {
    flex: none;
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    border-radius: 10px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--g) 70%, var(--bg)), var(--surface-2));
    color: color-mix(in srgb, var(--g) 40%, white);
  }
  .ident {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  h2 {
    margin: 0;
    font-size: 22px;
    line-height: 28px;
    overflow-wrap: anywhere;
  }
  .artist {
    margin: 0;
    color: var(--text-muted);
    font-size: 14px;
  }
  .meta {
    margin: 0;
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .why {
    margin-left: auto;
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 600;
  }
  .why.disagree {
    background: color-mix(in srgb, var(--warning) 16%, transparent);
    color: var(--warning);
  }

  .classify,
  .why-card {
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .line {
    display: grid;
    grid-template-columns: 110px 1fr;
    align-items: start;
    padding: 14px 24px;
  }
  .line + .line {
    border-top: 1px solid var(--border);
  }
  .line > .label {
    padding-top: 8px;
  }
  .content {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 30px;
    min-width: 0;
  }
  .content.wrap-chips {
    flex-wrap: wrap;
    gap: 8px;
  }
  .content.col2 {
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }
  .guessrow,
  .alts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .guess {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 14px;
    border: 1px solid var(--accent);
    border-radius: var(--radius-md);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--accent);
  }
  .guess i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .guess b {
    color: var(--text);
    font-size: 14px;
    font-weight: 600;
  }
  .guess .conf {
    font-size: 12px;
    font-weight: 700;
  }
  .label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
  }
  .chip:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .chip.static {
    cursor: default;
  }
  .chip i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .chip:hover:not(:disabled),
  .chip.on {
    border-color: var(--accent);
  }
  .chip.on {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .chip.plus {
    background: transparent;
    border-style: dashed;
    color: var(--text-muted);
  }
  .chip.small {
    height: 28px;
    gap: 6px;
  }
  .chip.okchip {
    color: var(--accent);
  }
  .gstate {
    color: var(--text-dim);
    font-size: 11px;
    font-weight: 600;
  }
  .gstate.dbt {
    color: var(--warning);
  }
  .newgenre {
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
    min-width: 18px;
    text-align: center;
    background: var(--surface-3);
    border-radius: 4px;
    color: var(--text-muted);
    font: 10.5px var(--font-mono);
  }
  .dim {
    color: var(--text-dim);
    font-size: 11.5px;
  }

  .why-card {
    padding: 14px 24px 16px;
  }
  .whead {
    display: flex;
    align-items: baseline;
    gap: 12px;
    margin-bottom: 8px;
  }
  .why-card ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .why-card li {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .nt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .nt b {
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nt small {
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .play {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 50%;
    color: var(--text);
    cursor: pointer;
  }
  .play:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }
  .tip {
    display: inline-flex;
  }
  .keys {
    margin: 0;
    color: var(--text-dim);
    font: 11px var(--font-mono);
    letter-spacing: 0.3px;
    text-align: center;
  }

  .summary {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    margin-top: 48px;
    padding: 36px 28px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    text-align: center;
    color: var(--text-muted);
  }
  .summary :global(svg) {
    color: var(--accent);
  }
  .summary p {
    margin: 0;
    max-width: 460px;
  }
  .summary .acc {
    color: var(--text);
    font-size: 40px;
    font-weight: 700;
  }
  .summary .gain {
    color: var(--success);
    font-weight: 600;
  }
  .summary .gain.down {
    color: var(--warning);
  }
  .summary .actions {
    margin-top: 12px;
  }

  /* Painel do modelo */
  .side {
    flex: none;
    width: 300px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    overflow-y: auto;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .box h3 {
    margin: 0;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .box p {
    margin: 0;
  }
  .accrow {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }
  .accrow strong {
    font-size: 30px;
    line-height: 1;
  }
  .btns {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .side ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .conf li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
  }
  .pair {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .cnt {
    flex: none;
    min-width: 28px;
    text-align: right;
    color: var(--text-muted);
    font-size: 12px;
  }
  .genres li {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
  }
  .genres i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .gn {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    flex: none;
    white-space: nowrap;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--surface-3);
    color: var(--text-dim);
    font-size: 10.5px;
    font-weight: 600;
  }
  .badge.ok {
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success);
  }
  .x {
    flex: none;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    background: none;
    border: 0;
    border-radius: 6px;
    color: var(--text-dim);
    cursor: pointer;
  }
  .x:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text);
  }
  .x:disabled {
    opacity: 0.3;
    cursor: default;
  }
</style>
