<!-- Painel de waveform (spec §10.7.1): visão geral da faixa inteira + detalhe com zoom que rola
     sob um playhead fixo. Desenhado em canvas; as cores vêm dos tokens `waveform-*` do tema. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../ui/Icon.svelte';
  import { t } from '../../i18n';
  import { isFirstBeatKeepGridKey, isFirstBeatKey } from '../../shortcuts';
  import type { TrackRow } from '../../ipc';
  import {
    activeLoop,
    addLoopAt,
    addMemoryCue,
    createLoop,
    deleteCue,
    exitLoop,
    gridStart,
    hasGrid,
    hotCue,
    jumpToCue,
    loadWaveform,
    loopKeyDigit,
    loopKeyDown,
    playback,
    resizeLoop,
    seek,
    setFirstBeat,
    setHotCue,
    setZoom,
    toggleLoop,
    togglePlay,
    wave,
  } from '../../stores/waveform.svelte';
  import { beatsBetween, beatsLabel } from '../../beatgrid';
  import type { Cue } from '../../ipc';
  import { layout } from '../../stores/layout.svelte';
  import { formatTime, mixBands, parseColor, peak, type Rgb } from '../../waveform';

  let { row, keys = true }: { row: TrackRow | undefined; keys?: boolean } = $props();

  let overview = $state<HTMLCanvasElement>();
  let detail = $state<HTMLCanvasElement>();
  let width = $state(800);
  const SLOTS = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'];
  const OVERVIEW_H = 48;
  const DETAIL_H = $derived(layout.waveDetail);

  $effect(() => {
    wave.bpm = row?.bpm ?? null;
  });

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

  /** Faixa do loop sobre a waveform: fundo translúcido e bordas na cor do cue. */
  function loopBand(ctx: CanvasRenderingContext2D, x1: number, x2: number, h: number, color: string, active: boolean): void {
    const w = Math.max(2, x2 - x1);
    ctx.globalAlpha = active ? 0.34 : 0.18;
    ctx.fillStyle = color;
    ctx.fillRect(x1, 0, w, h);
    ctx.globalAlpha = 1;
    ctx.fillRect(x1, 0, 1, h);
    ctx.fillRect(x1 + w - 1, 0, 1, h);
    if (active) {
      ctx.fillRect(x1, 0, w, 2);
      ctx.fillRect(x1, h - 2, w, 2);
    }
  }

  /** Letra do marcador: slot do hot cue/loop, `M` para memória e `L` para loop de memória. */
  const mark = (c: Cue): string => c.slot ?? (c.kind === 'loop' ? 'L' : 'M');

  function drawOverview(): void {
    if (!overview) return;
    const ctx = setup(overview, OVERVIEW_H);
    const d = wave.data;
    if (!ctx || !d) return;
    const pal = colors(overview);
    const per = d.count / width;
    for (let x = 0; x < width; x++) column(ctx, x, OVERVIEW_H, peak(d, x * per, (x + 1) * per), pal);
    const px = (wave.position / d.durationMs) * width;
    const text = getComputedStyle(overview).getPropertyValue('--text');
    for (const c of wave.cues) {
      if (!c.length_ms) continue;
      const x1 = (c.position_ms / d.durationMs) * width;
      const x2 = ((c.position_ms + c.length_ms) / d.durationMs) * width;
      loopBand(ctx, x1, x2, OVERVIEW_H, c.color ?? text, wave.activeLoop === c.id);
    }
    for (const c of wave.cues) {
      const x = Math.round((c.position_ms / d.durationMs) * width);
      ctx.fillStyle = c.color ?? getComputedStyle(overview).getPropertyValue('--text');
      ctx.fillRect(x - 1, 0, 2, OVERVIEW_H);
      ctx.fillRect(x - 1, 0, 9, 11);
      ctx.fillStyle = getComputedStyle(overview).getPropertyValue('--bg');
      ctx.font = '700 9px sans-serif';
      ctx.fillText(mark(c), x + 1, 9);
    }
    ctx.fillStyle = getComputedStyle(overview).getPropertyValue('--text');
    ctx.fillRect(Math.round(px) - 1, 0, 2, OVERVIEW_H);
  }

  /** Linhas de tempo (finas) e de compasso (grossas) do grid, só quando há espaço para ler. */
  /** A batida é início de frase (de 16 tempos) a partir do ponto conhecido; sem ele, não marca. */
  function isPhraseStart(ms: number, bpm: number): boolean {
    if (wave.phraseStart == null) return false;
    const beats = (ms - wave.phraseStart) / (60_000 / bpm);
    return Math.abs(beats - Math.round(beats)) < 0.05 && Math.round(beats) % 16 === 0;
  }

  function drawGrid(ctx: CanvasRenderingContext2D, center: number): void {
    const bpm = wave.bpm as number;
    const pxPerMs = width / (wave.zoom * 1000);
    const beatPx = pxPerMs * (60_000 / bpm);
    if (beatPx * 4 < 6) return; // compassos colados demais: não desenha
    const half = (width / 2) / pxPerMs;
    // Padrão do Rekordbox: tempos 2, 3 e 4 em linhas claras de altura total; o tempo 1 do
    // compasso em vermelho, mais grosso e com a marca na base (o topo fica livre para os cues).
    const cs = getComputedStyle(detail as HTMLElement);
    const beatColor = cs.getPropertyValue('--text');
    const barColor = cs.getPropertyValue('--danger');
    for (const b of beatsBetween(gridStart(), bpm, wave.position - half, wave.position + half)) {
      // A grade não existe antes do começo do arquivo (a bandeira de frase caía no vazio).
      if (b.ms < -1) continue;
      const bar = b.index === 0;
      const phrase = bar && isPhraseStart(b.ms, bpm);
      if (!bar && beatPx < 5) continue;
      const x = Math.round(center + (b.ms - wave.position) * pxPerMs);
      if (bar) {
        ctx.globalAlpha = 1;
        ctx.fillStyle = barColor;
        ctx.fillRect(x - 1, 0, phrase ? 4 : 2, DETAIL_H);
        // Marcas só na base: o topo é dos cues.
        if (phrase) {
          ctx.fillRect(x - 1, DETAIL_H - 13, 22, 13);
          ctx.fillStyle = cs.getPropertyValue('--bg');
          ctx.font = '700 9px sans-serif';
          ctx.fillText('▶ 1', x + 2, DETAIL_H - 3);
        } else {
          ctx.beginPath();
          ctx.moveTo(x - 5, DETAIL_H);
          ctx.lineTo(x + 5, DETAIL_H);
          ctx.lineTo(x, DETAIL_H - 6);
          ctx.closePath();
          ctx.fill();
        }
      } else {
        ctx.globalAlpha = 0.6;
        ctx.fillStyle = beatColor;
        ctx.fillRect(x, 0, 1, DETAIL_H);
      }
    }
    ctx.globalAlpha = 1;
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
    if (wave.showGrid && hasGrid()) drawGrid(ctx, center);
    const toX = (ms: number): number => center + ((ms - wave.position) / 1000 / wave.zoom) * width;
    const text = getComputedStyle(detail).getPropertyValue('--text');
    for (const c of wave.cues) {
      if (!c.length_ms) continue;
      const x1 = toX(c.position_ms);
      const x2 = toX(c.position_ms + c.length_ms);
      if (x2 < 0 || x1 > width) continue;
      loopBand(ctx, x1, x2, DETAIL_H, c.color ?? text, wave.activeLoop === c.id);
    }
    if (wave.draftLoop) {
      const accent = getComputedStyle(detail).getPropertyValue('--accent');
      loopBand(ctx, toX(wave.draftLoop.start), toX(wave.draftLoop.end), DETAIL_H, accent, true);
    }
    for (const c of wave.cues) {
      const x = Math.round(toX(c.position_ms));
      if (x < -20 || x > width + 20) continue;
      ctx.fillStyle = c.color ?? getComputedStyle(detail).getPropertyValue('--text');
      ctx.fillRect(x - 1, 0, 2, DETAIL_H);
      ctx.fillRect(x - 1, 0, 14, 14);
      ctx.fillStyle = getComputedStyle(detail).getPropertyValue('--bg');
      ctx.font = '700 10px sans-serif';
      ctx.fillText(mark(c), x + 2, 11);
    }
    ctx.fillStyle = getComputedStyle(detail).getPropertyValue('--accent');
    ctx.fillRect(Math.round(center) - 1, 0, 2, DETAIL_H);
  }

  // Redesenha ao mudar dados, posição, zoom ou largura.
  $effect(() => {
    void [wave.data, wave.position, wave.zoom, width, wave.cues, wave.bpm, wave.firstBeat, wave.phraseStart, wave.showGrid, DETAIL_H, wave.activeLoop, wave.draftLoop];
    drawOverview();
    drawDetail();
  });

  function overviewClick(e: MouseEvent): void {
    if (!wave.data) return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    seek(((e.clientX - r.left) / r.width) * wave.data.durationMs);
  }

  let drag: { x: number; pos: number } | null = null;
  /** Alt+arrastar desenha um loop: ponto onde começou, em ms do arquivo. */
  let loopDrag: number | null = null;

  /** Ms do arquivo sob o ponteiro no detalhe (o centro é o playhead). */
  function detailMs(e: PointerEvent): number {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return wave.position + ((e.clientX - r.left - r.width / 2) / r.width) * wave.zoom * 1000;
  }

  function detailDown(e: PointerEvent): void {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    if (e.altKey) {
      loopDrag = detailMs(e);
      wave.draftLoop = { start: loopDrag, end: loopDrag };
      return;
    }
    drag = { x: e.clientX, pos: wave.position };
  }
  function detailUp(): void {
    drag = null;
    const d = wave.draftLoop;
    loopDrag = null;
    wave.draftLoop = null;
    if (d) void addLoopAt(d.start, d.end);
  }
  function detailMove(e: PointerEvent): void {
    if (loopDrag !== null) {
      const ms = detailMs(e);
      wave.draftLoop = { start: Math.min(loopDrag, ms), end: Math.max(loopDrag, ms) };
      return;
    }
    if (!drag) return;
    // Arrastar para a esquerda avança, como puxar a faixa por baixo do playhead.
    seek(drag.pos - ((e.clientX - drag.x) / width) * wave.zoom * 1000);
  }
  function detailWheel(e: WheelEvent): void {
    e.preventDefault();
    setZoom(wave.zoom * (e.deltaY > 0 ? 1.15 : 1 / 1.15));
  }

  /** Campo em que o usuário digita texto (aí as teclas não são atalhos). */
  function isTyping(el: HTMLElement | null): boolean {
    if (!el) return false;
    if (el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable) return true;
    return el.tagName === 'INPUT' && !['checkbox', 'radio', 'button', 'range'].includes((el as HTMLInputElement).type);
  }

  /** O botão em foco só "clica" com Espaço ao soltar a tecla: o atalho precisa impedir isso. */
  function onkeyup(e: KeyboardEvent): void {
    if (keys && wave.data && e.code === 'Space' && !isTyping(e.target as HTMLElement | null)) e.preventDefault();
  }

  function onkeydown(e: KeyboardEvent): void {
    const el = e.target as HTMLElement | null;
    if (!keys || !wave.data || e.ctrlKey || e.metaKey || isTyping(el)) return;
    // `L` + duração (`L` `4`, `L` `1` `6`…): loop de memória do tamanho digitado.
    const anyDigit = /^(?:Digit|Numpad)(\d)$/.exec(e.code)?.[1];
    if (anyDigit && !e.shiftKey && !e.altKey && loopKeyDigit(anyDigit)) {
      e.preventDefault();
      return;
    }
    if (e.code === 'KeyL' && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      loopKeyDown();
      return;
    }
    const digit = /^Digit([1-8])$/.exec(e.code)?.[1];
    if (digit && e.shiftKey) {
      e.preventDefault();
      void setHotCue(SLOTS[Number(digit) - 1] as string);
      return;
    }
    if (digit && e.altKey) {
      e.preventDefault();
      const c = hotCue(SLOTS[Number(digit) - 1] as string);
      if (c) jumpToCue(c);
      return;
    }
    // ' (a tecla à esquerda do 1 no teclado ABNT2; `Backquote` é a posição física): o playhead
    // vira o primeiro tempo do compasso. Com Quantizar ligado e tocando, vai para a batida mais
    // próxima sem mexer na grade; Shift+' faz isso também com a música parada.
    if (isFirstBeatKey(e)) {
      e.preventDefault();
      void setFirstBeat();
      return;
    }
    if (isFirstBeatKeepGridKey(e)) {
      e.preventDefault();
      void setFirstBeat(true);
      return;
    }
    if (e.code === 'KeyM' && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      void addMemoryCue();
      return;
    }
    // Espaço é sempre tocar/pausar, mesmo com um botão em foco (senão ele "clicaria" o botão).
    if (e.code === 'Space') {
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
  const memoryLoops = $derived(wave.cues.filter((c) => c.kind === 'loop' && !c.slot));
  const sizeLabel = (beats: number): string => (beats === 0.25 ? '1/4' : beats === 0.5 ? '1/2' : String(beats));
  /** Duração do loop em tempos ("4"), ou em segundos quando não cabe no grid. */
  const loopLen = (c: Cue): string =>
    beatsLabel(c.length_ms ?? 0, wave.bpm) ?? t('loop-seconds', { seconds: ((c.length_ms ?? 0) / 1000).toFixed(1) });
</script>

<svelte:window {onkeydown} {onkeyup} />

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
      {#if hasGrid()}
        <span class="grid">
          <button class:on={wave.showGrid} aria-pressed={wave.showGrid} title={t('grid-show')} onclick={() => (wave.showGrid = !wave.showGrid)}>{t('grid-label')}</button>
          <button class:on={wave.snap} aria-pressed={wave.snap} title={t('grid-snap-hint')} onclick={() => (wave.snap = !wave.snap)}>{t('grid-snap')}</button>
          <button title={t('grid-first-hint')} disabled={!wave.data} onclick={() => setFirstBeat()}>{t('grid-first')}</button>
        </span>
      {/if}
      <span class="zoom">
        <button aria-label={t('wave-zoom-out')} onclick={() => setZoom(wave.zoom * 1.5)}><Icon name="minus" size={14} /></button>
        <span class="num">{t('wave-zoom', { seconds: Math.round(wave.zoom) })}</span>
        <button aria-label={t('wave-zoom-in')} onclick={() => setZoom(wave.zoom / 1.5)}><Icon name="plus" size={14} /></button>
      </span>
    </header>

    {#if wave.error}
      <p class="msg error">{t(`erro-${wave.error}`)}</p>
    {:else if wave.loading || !wave.data}
      <div class="analyzing" role="status" aria-live="polite" style:height="{OVERVIEW_H + DETAIL_H + 8}px">
        <div class="bars" aria-hidden="true">
          {#each Array.from({ length: 56 }, (_, i) => i) as i (i)}
            <i style:--d="{(i * 53) % 700}ms" style:--h="{22 + ((i * 37) % 60)}%"></i>
          {/each}
        </div>
        <span class="label"><i class="dot"></i>{t('wave-analyzing')}</span>
        <small>{t('wave-analyzing-hint')}</small>
      </div>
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
        ondblclick={() => addMemoryCue()}
        onpointerdown={detailDown}
        onpointermove={detailMove}
        onpointerup={detailUp}
        onpointercancel={() => {
          drag = null;
          loopDrag = null;
          wave.draftLoop = null;
        }}
        onwheel={detailWheel}
      >
        <canvas bind:this={detail} style:height="{DETAIL_H}px"></canvas>
      </div>
    </div>

    {#if wave.data}
      <div class="cues">
        <span class="label">{t('cue-hot')}</span>
        {#each SLOTS as slot (slot)}
          {@const c = hotCue(slot)}
          <span class="slot" class:filled={!!c} style:--c={c?.color ?? 'var(--border)'}>
            <button
              class="go"
              class:active={!!c && wave.activeLoop === c.id}
              title={c ? t(c.length_ms ? 'loop-hot-jump' : 'cue-jump', { slot }) : t(activeLoop() ? 'loop-hot-set' : 'cue-set', { slot })}
              onclick={() => (c ? jumpToCue(c) : setHotCue(slot))}
            >
              <b>{slot}</b>{#if c}<span class="num">{formatTime(c.position_ms)}</span>{/if}
              {#if c?.length_ms}<span class="len"><Icon name="loop" size={10} />{loopLen(c)}</span>{/if}
            </button>
            {#if c}<button class="del" aria-label={t('cue-delete')} onclick={() => deleteCue(c.id)}><Icon name="x" size={10} /></button>{/if}
          </span>
        {/each}
        <span class="label mem">{t('cue-memory', { count: wave.cues.filter((c) => c.kind === 'memory').length })}</span>
        {#each wave.cues.filter((c) => c.kind === 'memory') as c (c.id)}
          <span class="slot filled" style:--c={c.color ?? 'var(--text)'}>
            <button class="go" onclick={() => jumpToCue(c)}><span class="num">{formatTime(c.position_ms)}</span></button>
            <button class="del" aria-label={t('cue-delete')} onclick={() => deleteCue(c.id)}><Icon name="x" size={10} /></button>
          </span>
        {/each}
        <button class="add" title={t('cue-add-memory')} onclick={addMemoryCue}>+ M</button>

        <span class="label mem">{t('loop-memory', { count: memoryLoops.length })}</span>
        {#each memoryLoops as c (c.id)}
          <span class="slot filled" style:--c={c.color ?? 'var(--text)'}>
            <button class="go" class:active={wave.activeLoop === c.id} title={t(wave.activeLoop === c.id ? 'loop-exit' : 'loop-play')} onclick={() => toggleLoop(c)}>
              <Icon name="loop" size={10} /><span class="num">{formatTime(c.position_ms)}</span><span class="len">{loopLen(c)}</span>
            </button>
            <button class="del" aria-label={t('loop-delete')} onclick={() => deleteCue(c.id)}><Icon name="x" size={10} /></button>
          </span>
        {/each}
        <span class="loopctl" title={hasGrid() ? t('loop-hint') : t('loop-needs-bpm')}>
          <button aria-label={t('loop-halve')} disabled={!hasGrid()} onclick={() => resizeLoop(-1)}>½</button>
          <button class="add" disabled={!hasGrid()} onclick={() => createLoop()}>
            <Icon name="loop" size={11} />{t('loop-add', { beats: sizeLabel(wave.loopBeats) })}
          </button>
          <button aria-label={t('loop-double')} disabled={!hasGrid()} onclick={() => resizeLoop(1)}>×2</button>
          {#if activeLoop()}<button class="exit" onclick={exitLoop}>{t('loop-exit')}</button>{/if}
        </span>
      </div>
    {/if}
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
    flex-wrap: wrap;
    align-items: center;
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
  .cues {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
  }
  .cues .label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .cues .mem {
    margin-left: 10px;
  }
  .slot {
    display: flex;
    align-items: center;
    border: 1px solid var(--c);
    border-radius: 6px;
    overflow: hidden;
  }
  .slot.filled {
    background: color-mix(in srgb, var(--c) 18%, transparent);
  }
  .slot button {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    background: none;
    border: 0;
    color: var(--text);
    font-size: 11px;
    cursor: pointer;
  }
  .slot b {
    color: var(--c);
  }
  .slot .go.active {
    background: color-mix(in srgb, var(--c) 40%, transparent);
  }
  .slot .len {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    color: var(--text-muted);
  }
  .loopctl {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .loopctl button:not(.add) {
    padding: 2px 6px;
    background: none;
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text-muted);
    font-size: 11px;
    cursor: pointer;
  }
  .loopctl .add {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .loopctl .exit {
    color: var(--accent);
    border-color: var(--accent);
  }
  .loopctl button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .slot:not(.filled) b {
    color: var(--text-dim);
  }
  .slot .del {
    padding: 2px 4px;
    color: var(--text-dim);
  }
  .slot .del:hover {
    color: var(--danger);
  }
  .add {
    padding: 2px 8px;
    background: none;
    border: 1px dashed var(--border);
    border-radius: 6px;
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .add:hover {
    color: var(--accent);
    border-color: var(--accent);
  }
  .grid {
    display: flex;
    gap: 4px;
  }
  .grid button,
  .zoom .num {
    white-space: nowrap;
  }
  .grid button {
    padding: 1px 8px;
    background: none;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 11px;
    cursor: pointer;
  }
  .grid button.on {
    color: var(--accent);
    border-color: var(--accent);
  }
  .grid button:hover:not(:disabled) {
    color: var(--text);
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
  .analyzing {
    position: relative;
    display: grid;
    place-items: center;
    align-content: center;
    gap: 2px;
    overflow: hidden;
    border-radius: var(--radius-md);
    background: var(--bg);
    color: var(--text-muted);
  }
  .analyzing .bars {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    gap: 3px;
    padding: 0 6px;
    opacity: 0.35;
  }
  .analyzing .bars i {
    flex: 1;
    height: var(--h);
    border-radius: 2px;
    background: var(--accent);
    transform-origin: center;
    animation: wave-pulse 1.1s ease-in-out infinite;
    animation-delay: var(--d);
  }
  .analyzing .label,
  .analyzing small {
    position: relative;
    padding: 1px 10px;
    background: color-mix(in srgb, var(--bg) 80%, transparent);
    border-radius: 999px;
  }
  .analyzing .label {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text);
    font-weight: 600;
  }
  .analyzing small {
    color: var(--text-dim);
    font-size: 11px;
  }
  .analyzing .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    animation: wave-blink 1s ease-in-out infinite;
  }
  @keyframes wave-pulse {
    0%,
    100% {
      transform: scaleY(0.35);
    }
    50% {
      transform: scaleY(1);
    }
  }
  @keyframes wave-blink {
    50% {
      opacity: 0.25;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .analyzing .bars i,
    .analyzing .dot {
      animation: none;
    }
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
