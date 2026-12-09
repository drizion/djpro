/** Estado do painel de waveform: faixa carregada, posição do playhead e zoom (spec §10.7.1). */
import { t } from '../i18n';
import { ipc, isIpcError, type Cue, type CueResult } from '../ipc';
import { DEFAULT_LOOP_BEATS, loopDigits, loopMs, planFirstBeat, snapToBeat, stepLoop, wrapLoop } from '../beatgrid';
import { formatTime, type Waveform } from '../waveform';
import { lib, onBpmFinished, onRowsChanged, onTagsWriting, onTagsWritten } from './library.svelte';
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
  /** Tamanho dos loops novos, em tempos (1/4 a 64). */
  loopBeats: DEFAULT_LOOP_BEATS,
  /** Loop tocando em repetição (id do cue), se houver. */
  activeLoop: null as number | null,
  /** Loop sendo desenhado com Alt+arrastar (ms do arquivo). */
  draftLoop: null as { start: number; end: number } | null,
});

/** O loop ativo, se ainda existe. */
export const activeLoop = (): Cue | undefined =>
  wave.activeLoop === null ? undefined : wave.cues.find((c) => c.id === wave.activeLoop && c.length_ms);

/** Primeiro tempo efetivo: sem detecção, o grid começa em 0. */
export const gridStart = (): number => wave.firstBeat ?? 0;
export const hasGrid = (): boolean => wave.bpm != null && wave.bpm > 0;

/** Posição para um novo cue: no tempo mais próximo, se o grid existe e a quantização está ligada. */
export function cuePosition(ms: number): number {
  return wave.snap && hasGrid() ? snapToBeat(ms, gridStart(), wave.bpm as number) : ms;
}

/**
 * O usuário marca o tempo 1 (corrige o compasso). Com Quantizar ligado e a música tocando — ou com
 * `keepGrid` (Shift+', o jeito de fazer isso parado) — o clique/cursor vira o tempo 1 da batida do
 * grid mais próxima: BPM e fase não mudam, só qual batida abre o compasso. Nos outros casos o
 * playhead vira o tempo 1 exato e a grade se desloca até ele. A posição é lida no instante da chamada.
 */
export async function setFirstBeat(keepGrid = false): Promise<void> {
  const id = wave.trackId;
  if (id === null || !wave.data) return;
  const plan = planFirstBeat({
    positionMs: wave.position,
    firstMs: gridStart(),
    bpm: wave.bpm,
    quantize: wave.snap,
    playing: playback.playing,
    keepGrid,
  });
  if (plan.keepsGrid && wave.firstBeat !== null && Math.abs(plan.firstMs - wave.firstBeat) < 0.001) {
    toast(t('grid-first-already'));
    return;
  }
  try {
    const res = await ipc.trackBeatgridSet(id, plan.firstMs);
    if (id !== wave.trackId) return; // trocou de faixa durante a gravação
    wave.firstBeat = plan.firstMs;
    wave.phraseStart = plan.firstMs;
    lib.canUndo = res.can_undo;
    lib.canRedo = res.can_redo;
    if (plan.keepsGrid) toast(t('grid-first-kept', { time: formatTime(plan.firstMs) }));
  } catch (e) {
    toast(isIpcError(e) ? t(`erro-${e.code}`) : t('erro-desconhecido'), 'error');
  }
}

/** Reprodução da prévia: o playhead do painel acompanha o áudio. */
export const playback = $state({ playing: false });

let generation = 0;
let audio: HTMLAudioElement | null = null;
let frame = 0;
/** Posição no quadro anterior: o loop só repete ao *cruzar* o fim. */
let lastMs = 0;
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
  const loop = activeLoop();
  const back = loop ? wrapLoop(lastMs, ms, loop.position_ms, loop.length_ms as number) : null;
  if (back !== null) {
    seek(back);
  } else {
    wave.position = ms;
  }
  lastMs = wave.position;
  frame = requestAnimationFrame(tick);
}

export function pause(): void {
  playback.playing = false;
  cancelAnimationFrame(frame);
  audio?.pause();
  fake = null;
}

/**
 * Gravar tags troca o arquivo (cópia + renomear), e o `<audio>` continua preso ao antigo: o som
 * para. Ao fim da gravação reabrimos a faixa tocando e voltamos à mesma posição.
 */
function reopenAfterWrite(): void {
  const el = audio;
  const id = wave.trackId;
  if (!el || id === null || el.src.startsWith('blob:')) return; // da RAM: não depende do arquivo
  const wasPlaying = playback.playing;
  const from = el.currentTime > 0 ? el.currentTime : wave.position / 1000;
  void ipc.trackAudioUrl(id).then((url) => {
    if (el !== audio || !url) return;
    retries = 0;
    el.src = url;
    el.currentTime = from;
    if (wasPlaying) {
      el.play().catch(() => undefined);
      lastMs = from * 1000;
    }
  });
}
onTagsWritten(reopenAfterWrite);

/** Faixas maiores que isto continuam em streaming (e dependem de `reopenAfterWrite`). */
const MAX_RAM_BYTES = 256 * 1024 * 1024;

/**
 * Antes de gravar tags, passa a faixa que está no player para a memória: o `<audio>` deixa de
 * ler do arquivo, então a troca do arquivo durante a gravação não interrompe o som (spec §13.5).
 * Continua do mesmo ponto, tocando se estava tocando.
 */
async function detachFromFile(): Promise<void> {
  const el = audio;
  if (!el || el.src.startsWith('blob:') || !el.src) return;
  try {
    const res = await fetch(el.src);
    const blob = await res.blob();
    if (el !== audio || !res.ok || blob.size === 0 || blob.size > MAX_RAM_BYTES) return;
    const from = el.currentTime;
    const wasPlaying = playback.playing;
    const url = URL.createObjectURL(blob);
    el.src = url;
    ramUrl = url;
    el.currentTime = from;
    if (wasPlaying) await el.play().catch(() => undefined);
  } catch {
    // Sem a cópia em memória cai em `reopenAfterWrite`.
  }
}
onTagsWriting(detachFromFile);

const MAX_RETRIES = 3;
let retries = 0;

/**
 * Cria o `<audio>` da prévia. Se a leitura falhar no meio (HD USB ocupado ou oscilando), tenta
 * reabrir o arquivo e continuar da posição atual algumas vezes antes de desistir; só diz que o
 * formato não é suportado quando o erro é mesmo de formato/decodificação.
 */
function openAudio(url: string): HTMLAudioElement {
  const el = new Audio(url);
  el.addEventListener('error', () => {
    if (el !== audio) return;
    // Gravando tags: o arquivo está sendo trocado por uma cópia nova. Sem aviso de erro; o player
    // reabre a faixa quando a gravação termina (`reopenAfterWrite`).
    if (lib.writing) return;
    const code = el.error?.code ?? 0;
    const formatProblem = code === 3 || code === 4; // MEDIA_ERR_DECODE / SRC_NOT_SUPPORTED
    const wasPlaying = playback.playing;
    const from = el.currentTime > 0 ? el.currentTime * 1000 : wave.position;
    if (retries < MAX_RETRIES && (!formatProblem || from > 0)) {
      retries += 1;
      const delay = 300 * 2 ** (retries - 1);
      setTimeout(() => {
        if (el !== audio) return;
        el.src = url;
        el.currentTime = from / 1000;
        if (wasPlaying) el.play().catch(() => undefined);
      }, delay);
      return;
    }
    toast(t(formatProblem && from === 0 ? 'player-unsupported' : 'player-read-failed'), 'error');
    stopPlayback();
  });
  el.addEventListener('playing', () => {
    retries = 0;
  });
  return el;
}

/** Endereço `blob:` da faixa em memória (liberado ao trocar de player). */
let ramUrl: string | null = null;

function freeRam(): void {
  if (ramUrl) URL.revokeObjectURL(ramUrl);
  ramUrl = null;
}

function stopPlayback(): void {
  freeRam();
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
        freeRam();
        audio = openAudio(url);
        retries = 0;
      }
    }
    if (audio) {
      audio.currentTime = wave.position / 1000;
      await audio.play();
    } else {
      fake = { startedAt: performance.now(), from: wave.position };
    }
    playback.playing = true;
    lastMs = wave.position;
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
  wave.activeLoop = null;
  wave.draftLoop = null;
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
  lastMs = wave.position;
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
  if (!activeLoop()) wave.activeLoop = null;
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

/**
 * Marca (ou move) o hot cue `slot` (A–H) no playhead. Com um loop ativo, o slot guarda esse loop
 * (hot loop), como nos players.
 */
export async function setHotCue(slot: string): Promise<void> {
  const id = wave.trackId;
  if (id === null || !wave.data) return;
  const loop = activeLoop();
  if (loop) {
    await cueOp(() => ipc.cueSetHot(id, slot, loop.position_ms, loop.length_ms));
    const hot = hotCue(slot);
    if (hot?.length_ms) wave.activeLoop = hot.id;
    return;
  }
  await cueOp(() => ipc.cueSetHot(id, slot, cuePosition(wave.position)));
}

// ---- Loops (spec §10.7.2) ----

/** Cria um loop de memória de `beats` tempos no playhead e já o deixa tocando em repetição. */
export async function createLoop(beats = wave.loopBeats): Promise<void> {
  const id = wave.trackId;
  if (id === null || !wave.data) return;
  if (!hasGrid()) {
    toast(t('loop-needs-bpm'), 'error');
    return;
  }
  wave.loopBeats = beats;
  const start = cuePosition(wave.position);
  await addLoopAt(start, start + loopMs(beats, wave.bpm as number));
}

/** Loop de memória entre dois pontos (Alt+arrastar). Gruda no grid se a quantização está ligada. */
export async function addLoopAt(from: number, to: number): Promise<void> {
  const id = wave.trackId;
  if (id === null || !wave.data) return;
  const start = cuePosition(Math.min(from, to));
  const end = Math.min(cuePosition(Math.max(from, to)), wave.data.durationMs);
  if (end - start < 10) return;
  const before = new Set(wave.cues.map((c) => c.id));
  await cueOp(() => ipc.cueAddLoop(id, start, end - start));
  const made = wave.cues.find((c) => !before.has(c.id) && c.kind === 'loop');
  if (made) {
    wave.activeLoop = made.id;
    if (wave.position < start || wave.position >= end) seek(start);
  }
}

/** Liga a repetição do loop (indo ao início dele) ou desliga, se já é o ativo. */
export function toggleLoop(cue: Cue): void {
  if (wave.activeLoop === cue.id) {
    wave.activeLoop = null;
    return;
  }
  wave.activeLoop = cue.id;
  seek(cue.position_ms);
}

export function exitLoop(): void {
  wave.activeLoop = null;
}

/** Metade ou dobro: muda o tamanho dos próximos loops e, se houver, o do loop ativo. */
export async function resizeLoop(dir: -1 | 1): Promise<void> {
  wave.loopBeats = stepLoop(wave.loopBeats, dir);
  const id = wave.trackId;
  const loop = activeLoop();
  if (id === null || !loop || !hasGrid()) return;
  const beats = (loop.length_ms as number) / loopMs(1, wave.bpm as number);
  const length = loopMs(stepLoop(beats, dir), wave.bpm as number);
  await cueOp(() => ipc.cueUpdate(id, loop.id, { length_ms: Math.round(length) }));
}

/** Teclado `L` + duração: os dígitos que vêm logo depois do `L` escolhem o tamanho. */
let loopKey: { buffer: string; timer: ReturnType<typeof setTimeout> } | null = null;
const LOOP_KEY_WAIT = 700;

function finishLoopKey(beats: number | null): void {
  if (loopKey) clearTimeout(loopKey.timer);
  const typed = loopKey?.buffer ?? '';
  loopKey = null;
  if (beats !== null) void createLoop(beats);
  else if (typed === '') {
    // Só `L`: sai do loop ativo ou cria um do tamanho atual.
    if (activeLoop()) exitLoop();
    else void createLoop();
  }
}

/** `L` pressionado. */
export function loopKeyDown(): void {
  if (loopKey) clearTimeout(loopKey.timer);
  loopKey = { buffer: '', timer: setTimeout(() => finishLoopKey(null), LOOP_KEY_WAIT) };
}

/** Dígito depois do `L`; `false` se não havia `L` pendente (o dígito segue o uso normal). */
export function loopKeyDigit(d: string): boolean {
  if (!loopKey) return false;
  clearTimeout(loopKey.timer);
  loopKey.buffer += d;
  const r = loopDigits(loopKey.buffer);
  if (r.done) finishLoopKey(r.beats ?? null);
  else {
    const beats = r.beats;
    loopKey.timer = setTimeout(() => finishLoopKey(beats), LOOP_KEY_WAIT);
  }
  return true;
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

/** Leva o playhead ao cue (e continua tocando se já estava tocando). Num loop, liga a repetição. */
export function jumpToCue(cue: Cue): void {
  if (cue.length_ms) {
    if (wave.activeLoop !== cue.id) toggleLoop(cue);
    else seek(cue.position_ms);
    return;
  }
  seek(cue.position_ms);
}

/** O que ocupa o slot A–H: hot cue ou hot loop. */
export const hotCue = (slot: string): Cue | undefined => wave.cues.find((c) => c.slot === slot);

/** Relê o grid da faixa aberta: o painel guarda o que leu ao abrir, e uma reanálise de BPM troca o grid no banco. */
export async function reloadBeatgrid(): Promise<void> {
  const id = wave.trackId;
  if (id === null) return;
  const first = await ipc.trackBeatgrid(id).catch(() => null);
  if (id !== wave.trackId) return;
  wave.firstBeat = first?.first_beat_ms ?? null;
  wave.phraseStart = first?.phrase_start_ms ?? null;
}
onBpmFinished(() => void reloadBeatgrid());

// Desfazer/refazer global que mexe nos cues da faixa aberta: recarrega a lista.
onRowsChanged((rows) => {
  const id = wave.trackId;
  if (id !== null && rows.some((r) => r.id === id)) {
    void reloadBeatgrid();
    void ipc.cueList(id).then((c) => {
      wave.cues = c;
      if (!activeLoop()) wave.activeLoop = null;
    });
  }
});
