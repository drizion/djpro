/** Estado do painel de waveform: faixa carregada, posição do playhead e zoom (spec §10.7.1). */
import { t } from '../i18n';
import { ipc, isIpcError } from '../ipc';
import type { Waveform } from '../waveform';
import { toast } from './toast.svelte';

export const ZOOM_MIN = 2;
export const ZOOM_MAX = 64;

export const wave = $state({
  trackId: null as number | null,
  data: null as Waveform | null,
  loading: false,
  /** Código de erro estável (`erro-<código>`), se a decodificação falhou. */
  error: null as string | null,
  /** Posição do playhead em ms. */
  position: 0,
  /** Segundos visíveis no detalhe. */
  zoom: 12,
});

/** Reprodução da prévia: o playhead do painel acompanha o áudio. */
export const playback = $state({ playing: false });

let generation = 0;
let audio: HTMLAudioElement | null = null;
let frame = 0;
/** Sem backend real (modo `?mock`) o tempo corre num relógio simulado, sem som. */
let fake: { startedAt: number; from: number } | null = null;

function tick(): void {
  if (!playback.playing || !wave.data) return;
  const ms = audio ? audio.currentTime * 1000 : fake ? fake.from + (performance.now() - fake.startedAt) : 0;
  if (ms >= wave.data.durationMs) {
    wave.position = wave.data.durationMs;
    pause();
    return;
  }
  wave.position = ms;
  frame = requestAnimationFrame(tick);
}

export function pause(): void {
  playback.playing = false;
  cancelAnimationFrame(frame);
  audio?.pause();
  fake = null;
}

function stopPlayback(): void {
  pause();
  if (audio) {
    audio.removeAttribute('src');
    audio.load();
    audio = null;
  }
}

/** Toca ou pausa a prévia a partir do playhead. */
export async function togglePlay(): Promise<void> {
  const id = wave.trackId;
  if (!wave.data || id === null) return;
  if (playback.playing) return pause();
  if (wave.position >= wave.data.durationMs) wave.position = 0;
  try {
    if (!audio && !fake) {
      const url = await ipc.trackAudioUrl(id);
      if (id !== wave.trackId) return; // trocou de faixa enquanto preparava
      if (url) {
        audio = new Audio(url);
        audio.addEventListener('error', () => {
          toast(t('player-unsupported'), 'error');
          stopPlayback();
        });
      }
    }
    if (audio) {
      audio.currentTime = wave.position / 1000;
      await audio.play();
    } else {
      fake = { startedAt: performance.now(), from: wave.position };
    }
    playback.playing = true;
    frame = requestAnimationFrame(tick);
  } catch {
    toast(t('player-unsupported'), 'error');
    stopPlayback();
  }
}

/** Carrega a waveform da faixa (ou limpa o painel com `null`). */
export async function loadWaveform(id: number | null): Promise<void> {
  if (id === wave.trackId && (wave.data || wave.loading)) return;
  const mine = ++generation;
  stopPlayback();
  wave.trackId = id;
  wave.data = null;
  wave.error = null;
  wave.position = 0;
  if (id === null) {
    wave.loading = false;
    return;
  }
  wave.loading = true;
  try {
    const data = await ipc.trackWaveform(id);
    if (mine === generation) wave.data = data;
  } catch (e) {
    if (mine === generation) wave.error = isIpcError(e) ? e.code : 'desconhecido';
  } finally {
    if (mine === generation) wave.loading = false;
  }
}

export function seek(ms: number): void {
  const max = wave.data?.durationMs ?? 0;
  wave.position = Math.max(0, Math.min(max, ms));
  if (audio) audio.currentTime = wave.position / 1000;
  if (fake) fake = { startedAt: performance.now(), from: wave.position };
}

export function setZoom(seconds: number): void {
  wave.zoom = Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, seconds));
}
