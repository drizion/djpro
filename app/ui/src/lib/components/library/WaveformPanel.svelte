<!-- Painel de waveform (spec §10.7.1): visão geral da faixa inteira + detalhe com zoom que rola
     sob um playhead fixo. Desenhado em canvas; as cores vêm dos tokens `waveform-*` do tema. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../ui/Icon.svelte';
  import { t } from '../../i18n';
  import type { TrackRow } from '../../ipc';
  import { loadWaveform, playback, seek, setZoom, togglePlay, wave } from '../../stores/waveform.svelte';
  import { formatTime, mixBands, parseColor, peak, type Rgb } from '../../waveform';

  let { row, keys = true }: { row: TrackRow | undefined; keys?: boolean } = $props();

  let overview = $state<HTMLCanvasElement>();
  let detail = $state<HTMLCanvasElement>();
  let width = $state(800);
  const OVERVIEW_H = 48;
  const DETAIL_H = 112;

  $effect(() => {
    const id = row?.id ?? null;
    untrack(() => void loadWaveform(id));
  });

  /** Cores do tema lidas na hora do desenho, para acompanhar a troca de tema. */
  function colors(el: HTMLElement): [Rgb, Rgb, Rgb] {
    const s = getComputedStyle(el);
    return (['low', 'mid', 'high'] as const).map((b) =>
      parseColor(s.getPropertyValue(`--waveform-${b}`)),
    ) as [Rgb, Rgb, Rgb];
  }

  function setup(c: HTMLCanvasElement, h: number): CanvasRenderingContext2D | null {
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(width * dpr);
    c.height = Math.round(h * dpr);
    const ctx = c.getContext('2d');
    ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx?.clearRect(0, 0, width, h);
    return ctx;
  }

  /** Uma coluna de pixels: altura pelo pico, cor pela mistura das bandas. */
  function column(
    ctx: CanvasRenderingContext2D,
    x: number,
    h: number,
    bands: [number, number, number],
    pal: [Rgb, Rgb, Rgb],
  ): void {
    const amp = Math.max(bands[0], bands[1], bands[2]) / 255;
    const [r, g, b] = mixBands(bands, pal);
    const half = Math.max(1, amp * (h / 2 - 1));
    ctx.fillStyle = `rgb(${r} ${g} ${b})`;
    ctx.fillRect(x, h / 2 - half, 1, half * 2);
  }

  function drawOverview(): void {
    if (!overview) return;
    const ctx = setup(overview, OVERVIEW_H);
    const d = wave.data;
    if (!ctx || !d) return;
    const pal = colors(overview);
    const per = d.count / width;
    for (let x = 0; x < width; x++) column(ctx, x, OVERVIEW_H, peak(d, x * per, (x + 1) * per), pal);
    const px = (wave.position / d.durationMs) * width;
    ctx.fillStyle = getComputedStyle(overview).getPropertyValue('--text');
    ctx.fillRect(Math.round(px) - 1, 0, 2, OVERVIEW_H);
  }

  function drawDetail(): void {
    if (!detail) return;
    const ctx = setup(detail, DETAIL_H);
    const d = wave.data;
    if (!ctx || !d) return;
    const pal = colors(detail);
    const center = width / 2;
    const binsPerPx = (wave.zoom * d.binsPerSec) / width;
    const centerBin = (wave.position / 1000) * d.binsPerSec;
    for (let x = 0; x < width; x++) {
      const from = centerBin + (x - center) * binsPerPx;
      if (from + binsPerPx < 0 || from >= d.count) continue;
      column(ctx, x, DETAIL_H, peak(d, from, from + binsPerPx), pal);
    }
    ctx.fillStyle = getComputedStyle(detail).getPropertyValue('--accent');
    ctx.fillRect(Math.round(center) - 1, 0, 2, DETAIL_H);
  }

  // Redesenha ao mudar dados, posição, zoom ou largura.
  $effect(() => {
    void [wave.data, wave.position, wave.zoom, width];
    drawOverview();
    drawDetail();
  });

  function overviewClick(e: MouseEvent): void {
    if (!wave.data) return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    seek(((e.clientX - r.left) / r.width) * wave.data.durationMs);
  }

  let drag: { x: number; pos: number } | null = null;

  function detailDown(e: PointerEvent): void {
    drag = { x: e.clientX, pos: wave.position };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function detailMove(e: PointerEvent): void {
    if (!drag) return;
    // Arrastar para a esquerda avança, como puxar a faixa por baixo do playhead.
    seek(drag.pos - ((e.clientX - drag.x) / width) * wave.zoom * 1000);
  }
  function detailWheel(e: WheelEvent): void {
    e.preventDefault();
    setZoom(wave.zoom * (e.deltaY > 0 ? 1.15 : 1 / 1.15));
  }

  function onkeydown(e: KeyboardEvent): void {
    const el = e.target as HTMLElement | null;
    if (!keys || !wave.data || e.ctrlKey || e.metaKey || el?.tagName === 'INPUT') return;
    if (e.code === 'Space' && el?.tagName !== 'BUTTON') {
      e.preventDefault();
      void togglePlay();
      return;
    }
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      seek(wave.position + (e.key === 'ArrowRight' ? 1 : -1) * (e.shiftKey ? 10_000 : 1_000));
    }
  }

  const title = $derived(row?.title ?? row?.rel_path.split('/').pop() ?? '');
</script>

<svelte:window {onkeydown} />

<section class="panel" bind:clientWidth={width}>
  {#if !row}
    <p class="msg">{t('wave-empty')}</p>
  {:else}
    <header>
      <button class="play" aria-label={t(playback.playing ? 'player-pause' : 'player-play')} disabled={!wave.data} onclick={togglePlay}>
        <Icon name={playback.playing ? 'pause' : 'play'} size={14} />
      </button>
      <strong>{row.artist ? `${row.artist} — ` : ''}{title}</strong>
      {#if row.bpm != null}<span class="num">{row.bpm.toFixed(2)} BPM</span>{/if}
      {#if row.key}<span class="num">{row.key}</span>{/if}
      <span class="time num">
        {formatTime(wave.position)} / {formatTime(wave.data?.durationMs ?? row.duration_ms ?? 0)}
      </span>
      <span class="zoom">
        <button aria-label={t('wave-zoom-out')} onclick={() => setZoom(wave.zoom * 1.5)}><Icon name="minus" size={14} /></button>
        <span class="num">{t('wave-zoom', { seconds: Math.round(wave.zoom) })}</span>
        <button aria-label={t('wave-zoom-in')} onclick={() => setZoom(wave.zoom / 1.5)}><Icon name="plus" size={14} /></button>
      </span>
    </header>

    {#if wave.error}
      <p class="msg error">{t(`erro-${wave.error}`)}</p>
    {:else if wave.loading || !wave.data}
      <p class="msg">{t('wave-loading')}</p>
    {/if}

    <div class="views" class:hidden={!wave.data}>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="overview" onclick={overviewClick} aria-label={t('wave-overview')}>
        <canvas bind:this={overview} style:height="{OVERVIEW_H}px"></canvas>
      </div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="detail"
        aria-label={t('wave-detail')}
        onpointerdown={detailDown}
        onpointermove={detailMove}
        onpointerup={() => (drag = null)}
        onpointercancel={() => (drag = null)}
        onwheel={detailWheel}
      >
        <canvas bind:this={detail} style:height="{DETAIL_H}px"></canvas>
      </div>
    </div>
  {/if}
</section>

<style>
  .panel {
    min-height: 120px;
    padding: 8px 12px 12px;
    background: var(--surface-1);
    border-top: 1px solid var(--border);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 14px;
    margin-bottom: 8px;
    font-size: 12.5px;
  }
  header .num {
    color: var(--text-muted);
  }
  header .time {
    margin-left: auto;
    color: var(--text);
  }
  .play {
    display: flex;
    align-self: center;
    padding: 6px;
    background: var(--accent);
    border: 0;
    border-radius: 50%;
    color: var(--bg);
    cursor: pointer;
  }
  .play:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .zoom {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .zoom button {
    display: flex;
    padding: 3px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    cursor: pointer;
  }
  .zoom button:hover {
    color: var(--accent);
  }
  .msg {
    margin: 36px 0;
    text-align: center;
    color: var(--text-dim);
  }
  .msg.error {
    color: var(--danger);
  }
  .views {
    display: grid;
    gap: 6px;
  }
  .views.hidden {
    visibility: hidden;
    height: 0;
  }
  canvas {
    display: block;
    width: 100%;
    background: var(--bg);
    border-radius: var(--radius-md);
  }
  .overview {
    cursor: pointer;
  }
  .detail {
    cursor: grab;
    touch-action: none;
  }
  .detail:active {
    cursor: grabbing;
  }
</style>
