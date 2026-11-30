/** Estado do painel de waveform: faixa carregada, posição do playhead e zoom (spec §10.7.1). */
import { t } from '../i18n';
import { ipc, isIpcError, type Cue, type CueResult } from '../ipc';
import { snapToBeat } from '../beatgrid';
import type { Waveform } from '../waveform';
import { lib, onRowsChanged } from './library.svelte';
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
  /** Cues da faixa (hot cues A–H e memória), em ms do arquivo. */
  cues: [] as Cue[],
  /** BPM da faixa (vem da linha selecionada); sem ele não há grid. */
  bpm: null as number | null,
  /** Primeiro tempo do grid em ms do arquivo (detectado ou marcado pelo usuário). */
  firstBeat: null as number | null,
  /** Início de uma frase de 16 tempos (ms do arquivo), se conhecido. */
  phraseStart: null as number | null,
  showGrid: true,
  /** Cues grudam no tempo mais próximo do grid. */
  snap: true,
});

/** Primeiro tempo efetivo: sem detecção, o grid começa em 0. */
export const gridStart = (): number => wave.firstBeat ?? 0;
export const hasGrid = (): boolean => wave.bpm != null && wave.bpm > 0;

/** Posição para um novo cue: no tempo mais próximo, se o grid existe e a quantização está ligada. */
export function cuePosition(ms: number): number {
  return wave.snap && hasGrid() ? snapToBeat(ms, gridStart(), wave.bpm as number) : ms;
}

/** O usuário marca o primeiro tempo no playhead (corrige um grid detectado errado). */
export async function setFirstBeat(): Promise<void> {
  const id = wave.trackId;
  if (id === null || !wave.data) return;
  const ms = Math.round(wave.position);
  try {
    await ipc.trackBeatgridSet(id, ms);
    wave.firstBeat = ms;
    wave.phraseStart = ms;
  } catch (e) {
    toast(isIpcError(e) ? t(`erro-${e.code}`) : t('erro-desconhecido'), 'error');
  }
}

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
  wave.cues = [];
  wave.firstBeat = null;
  wave.phraseStart = null;
  wave.data = null;
  wave.error = null;
  wave.position = 0;
  if (id === null) {
    wave.loading = false;
    return;
  }
  wave.loading = true;
  try {
    const [data, cues, first] = await Promise.all([
      ipc.trackWaveform(id),
      ipc.cueList(id).catch(() => [] as Cue[]),
      ipc.trackBeatgrid(id).catch(() => null),
    ]);
    if (mine === generation) {
      wave.data = data;
      wave.cues = cues;
      wave.firstBeat = first?.first_beat_ms ?? null;
      wave.phraseStart = first?.phrase_start_ms ?? null;
    }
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

// ---- Cues (spec §10.7.2) ----

/** Aplica o resultado de uma alteração de cue: lista nova e botões de desfazer/refazer. */
function applyCues(res: CueResult): void {
  wave.cues = res.cues;
  lib.canUndo = res.can_undo;
  lib.canRedo = res.can_redo;
}

async function cueOp(run: () => Promise<CueResult>): Promise<void> {
  try {
    applyCues(await run());
  } catch (e) {
    toast(isIpcError(e) ? t(`erro-${e.code}`) : t('erro-desconhecido'), 'error');
  }
}

/** Marca (ou move) o hot cue `slot` (A–H) no playhead. */
export async function setHotCue(slot: string): Promise<void> {
  const id = wave.trackId;
  if (id !== null && wave.data) await cueOp(() => ipc.cueSetHot(id, slot, cuePosition(wave.position)));
}

/** Cue de memória no playhead. */
export async function addMemoryCue(): Promise<void> {
  const id = wave.trackId;
  if (id !== null && wave.data) await cueOp(() => ipc.cueAddMemory(id, cuePosition(wave.position)));
}

export async function deleteCue(cue: number): Promise<void> {
  const id = wave.trackId;
  if (id !== null) await cueOp(() => ipc.cueDelete(id, cue));
}

/** Leva o playhead ao cue (e continua tocando se já estava tocando). */
export function jumpToCue(cue: Cue): void {
  seek(cue.position_ms);
}

export const hotCue = (slot: string): Cue | undefined => wave.cues.find((c) => c.kind === 'hot' && c.slot === slot);

// Desfazer/refazer global que mexe nos cues da faixa aberta: recarrega a lista.
onRowsChanged((rows) => {
  const id = wave.trackId;
  if (id !== null && rows.some((r) => r.id === id)) void ipc.cueList(id).then((c) => (wave.cues = c));
});
