<!-- Comparar A/B (spec §7.5): as versões de um grupo de duplicatas tocam juntas, alinhadas pela
     fingerprint; só a escolhida sai no som. X alterna, 1–9 escolhe, Espaço toca/pausa. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './ui/Icon.svelte';
  import { t } from '../i18n';
  import { ipc, type DupMember } from '../ipc';
  import { needsResync, nextVersion, toReference, toVersion, versionLetter } from '../abcompare';
  import { formatTime } from '../waveform';

  let { members, quality, onclose }: { members: DupMember[]; quality: (m: DupMember) => string; onclose: () => void } =
    $props();

  type Version = { offset: number; aligned: boolean; audio: HTMLAudioElement | null; failed: boolean };
  let versions = $state<Version[]>([]);
  let ready = $state(false);
  let active = $state(0);
  let playing = $state(false);
  /** Posição na linha do tempo da referência (versão A), em ms. */
  let position = $state(0);
  let duration = $state(0);
  let frame = 0;
  /** Sem backend real (`?mock`) o tempo corre num relógio simulado, sem som. */
  let fake: { startedAt: number; from: number } | null = null;

  onMount(() => {
    let alive = true;
    void (async () => {
      const ids = members.map((m) => m.id);
      const [align, urls] = await Promise.all([
        ipc.duplicatesAlign(ids).catch(() => ids.map((id) => ({ id, offset_ms: 0, aligned: false }))),
        Promise.all(ids.map((id) => ipc.trackAudioUrl(id).catch(() => null))),
      ]);
      if (!alive) return;
      versions = ids.map((id, i) => {
        const a = align.find((x) => x.id === id);
        const url = urls[i];
        const audio = url ? new Audio(url) : null;
        if (audio) {
          audio.preload = 'auto';
          audio.muted = i !== 0;
          audio.addEventListener('error', () => (versions[i]!.failed = true));
          audio.addEventListener('loadedmetadata', () => {
            if (i === 0 && Number.isFinite(audio.duration)) duration = audio.duration * 1000;
          });
        }
        return { offset: i === 0 ? 0 : (a?.offset_ms ?? 0), aligned: i === 0 || !!a?.aligned, audio, failed: false };
      });
      if (!urls[0]) duration = 6 * 60_000;
      ready = true;
    })();
    return () => {
      alive = false;
      stop();
      for (const v of versions) {
        v.audio?.pause();
        v.audio?.removeAttribute('src');
        v.audio?.load();
      }
    };
  });

  function now(): number {
    const v = versions[active];
    if (v?.audio) return toReference(v.audio.currentTime * 1000, v.offset);
    if (fake) return fake.from + (performance.now() - fake.startedAt);
    return position;
  }

  function tick(): void {
    if (!playing) return;
    position = Math.min(now(), duration || Infinity);
    if (duration && position >= duration) {
      pause();
      return;
    }
    frame = requestAnimationFrame(tick);
  }

  function stop(): void {
    playing = false;
    cancelAnimationFrame(frame);
    fake = null;
  }

  function pause(): void {
    position = now();
    stop();
    for (const v of versions) v.audio?.pause();
  }

  /** Leva todas as versões ao mesmo ponto da música. */
  function seek(ms: number): void {
    position = Math.max(0, Math.min(duration || ms, ms));
    for (const v of versions) if (v.audio) v.audio.currentTime = toVersion(position, v.offset) / 1000;
    if (fake) fake = { startedAt: performance.now(), from: position };
  }

  async function play(): Promise<void> {
    if (!ready) return;
    seek(position);
    const real = versions.filter((v) => v.audio && !v.failed);
    if (real.length) await Promise.all(real.map((v) => v.audio!.play().catch(() => (v.failed = true))));
    else fake = { startedAt: performance.now(), from: position };
    playing = true;
    frame = requestAnimationFrame(tick);
  }

  function toggle(): void {
    if (playing) pause();
    else void play();
  }

  /** Passa o som para a versão `i`, no mesmo ponto da música. */
  function choose(i: number): void {
    if (i < 0 || i >= versions.length || i === active) return;
    const from = versions[active];
    const to = versions[i];
    if (from?.audio && to?.audio) {
      const target = needsResync(from.audio.currentTime * 1000, from.offset, to.audio.currentTime * 1000, to.offset);
      if (target !== null) to.audio.currentTime = target / 1000;
    }
    versions.forEach((v, j) => {
      if (v.audio) v.audio.muted = j !== i;
    });
    active = i;
  }

  function isTyping(el: HTMLElement | null): boolean {
    return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable) && (el as HTMLInputElement).type !== 'range';
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.ctrlKey || e.metaKey || e.altKey || isTyping(e.target as HTMLElement | null)) return;
    if (e.code === 'KeyX') {
      e.preventDefault();
      choose(nextVersion(active, versions.length));
    } else if (e.code === 'Space') {
      e.preventDefault();
      toggle();
    } else if (/^Digit[1-9]$/.test(e.code)) {
      e.preventDefault();
      choose(Number(e.code.slice(5)) - 1);
    } else if (e.code === 'Escape') {
      e.preventDefault();
      onclose();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="ab" role="group" aria-label={t('ab-title')}>
  <div class="bar">
    <button class="play" aria-label={t(playing ? 'player-pause' : 'player-play')} disabled={!ready} onclick={toggle}>
      <Icon name={playing ? 'pause' : 'play'} size={14} />
    </button>
    <input
      type="range"
      min="0"
      max={Math.max(1, Math.round(duration))}
      step="100"
      value={Math.round(position)}
      aria-label={t('ab-position')}
      oninput={(e) => seek(Number((e.currentTarget as HTMLInputElement).value))}
    />
    <span class="num time">{formatTime(position)} / {formatTime(duration)}</span>
    <button class="close" aria-label={t('ab-close')} onclick={onclose}><Icon name="x" size={14} /></button>
  </div>
  <div class="versions" role="radiogroup" aria-label={t('ab-versions')}>
    {#each members as m, i (m.id)}
      {@const v = versions[i]}
      <button
        role="radio"
        aria-checked={active === i}
        class:on={active === i}
        disabled={!ready || v?.failed}
        title={`${m.source}/${m.rel_path}`}
        onclick={() => choose(i)}
      >
        <b>{versionLetter(i)}</b>
        <span class="num">{quality(m)}</span>
        {#if v?.failed}<em>{t('ab-unplayable')}</em>{:else if v && !v.aligned}<em>{t('ab-not-aligned')}</em>{/if}
      </button>
    {/each}
  </div>
  <p class="hint">{t('ab-hint')}</p>
</div>

<style>
  .ab {
    display: grid;
    gap: 8px;
    margin-top: 10px;
    padding: 10px 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .bar input {
    flex: 1;
    accent-color: var(--accent);
  }
  .play {
    display: flex;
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
  .time {
    color: var(--text-muted);
    font-size: 12px;
  }
  .close {
    display: flex;
    padding: 4px;
    background: none;
    border: 0;
    color: var(--text-dim);
    cursor: pointer;
  }
  .close:hover {
    color: var(--text);
  }
  .versions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .versions button {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px;
    background: none;
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }
  .versions button.on {
    color: var(--text);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
  .versions button.on b {
    color: var(--accent);
  }
  .versions button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .versions em {
    font-style: normal;
    color: var(--warning);
    font-size: 11px;
  }
  .hint {
    margin: 0;
    color: var(--text-dim);
    font-size: 11px;
  }
</style>
