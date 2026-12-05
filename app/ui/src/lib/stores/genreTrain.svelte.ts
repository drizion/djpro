/**
 * Treinar gênero (spec §11.2.3): o app escolhe a próxima faixa para ensinar e o DJ decide uma a
 * uma. Cada decisão é uma edição comum (histórico, Ctrl+Z). O modelo só é refeito ao começar e ao
 * terminar um lote; o painel mostra as contagens de agora, mas o acerto só muda no fim do lote.
 */
import { t } from '../i18n';
import { ipc, type ModelStatus, type TrainCard, type TrainItem } from '../ipc';
import { labelOf } from './families.svelte';
import { applyEdits, confirmGenres, doubtGenres, forgetGenreTraining, onRowsChanged, undo, untrainGenres } from './library.svelte';
import { toast } from './toast.svelte';
import { loadWaveform, pause, seek, togglePlay, wave } from './waveform.svelte';

/** Ponto de partida da prévia, como no Garimpo quando a faixa ainda não tem drop analisado. */
const PREVIEW_START = 0.3;
const PREFETCH = 3;

export const train = $state({
  items: [] as TrainItem[],
  index: 0,
  loading: false,
  status: null as ModelStatus | null,
  /** O "por quê" da faixa atual: as 3 confirmadas mais parecidas. */
  card: null as TrainCard | null,
  /** Faixas puladas nesta sessão: o app não as oferece de novo agora. */
  skipped: [] as number[],
  /** Decisões que ensinam (pular não conta). */
  decided: 0,
  /** Acerto do modelo no começo do lote, para mostrar "+N pts neste lote". */
  base: null as number | null,
  done: false,
  refreshing: false,
  /** Par de gêneros que o modelo confunde: o lote só traz faixas desses dois. */
  focus: null as [string, string] | null,
  autoplay: localStorage.getItem('djpro.treinar.autoplay') !== '0',
  /** Última faixa que o DJ confirmou, para "Tirar a última do treino". */
  last: null as number | null,
  /** Vizinha tocando ("por quê"): o DJ confere se o palpite faz sentido ouvindo. */
  previewing: null as number | null,
});

let preview: HTMLAudioElement | null = null;

export function stopPreview(): void {
  preview?.pause();
  preview = null;
  train.previewing = null;
}

/** Toca ou pausa uma faixa parecida (a partir de 30%), sem trocar a faixa em treino. */
export async function previewTrack(id: number): Promise<void> {
  if (train.previewing === id) return stopPreview();
  stopPreview();
  pause();
  const url = await ipc.trackAudioUrl(id).catch(() => null);
  if (!url) return;
  const audio = new Audio(url);
  preview = audio;
  train.previewing = id;
  audio.addEventListener('loadedmetadata', () => (audio.currentTime = audio.duration * PREVIEW_START), { once: true });
  audio.addEventListener('ended', stopPreview);
  audio.addEventListener('error', stopPreview);
  await audio.play().catch(stopPreview);
}

/** Passos do lote, para o desfazer saber se há uma edição para desfazer (pular não edita). */
let trail: { acted: boolean; id: number }[] = [];

export const current = (): TrainItem | undefined => train.items[train.index];

// Linhas alteradas por edição ou desfazer entram no lote sem recarregar.
onRowsChanged((rows) => {
  const byId = new Map(rows.map((r) => [r.id, r]));
  train.items = train.items.map((it) => {
    const row = byId.get(it.row.id);
    return row ? { ...it, row } : it;
  });
});

export function setAutoplay(on: boolean): void {
  train.autoplay = on;
  localStorage.setItem('djpro.treinar.autoplay', on ? '1' : '0');
}

async function refreshStatus(): Promise<void> {
  try {
    train.status = await ipc.genreModelStatus();
  } catch {
    // o painel só fica com os números antigos
  }
}

/** Começa um lote: o app treina com o que já foi confirmado e escolhe as próximas faixas. */
export async function startBatch(focus: [string, string] | null = train.focus): Promise<void> {
  train.loading = true;
  train.done = false;
  train.focus = focus;
  train.decided = 0;
  train.index = 0;
  train.card = null;
  trail = [];
  try {
    train.items = await ipc.genreTrainQueue(train.skipped, focus);
    await refreshStatus();
    train.base = train.status?.accuracy ?? null;
  } finally {
    train.loading = false;
  }
  if (train.items.length) await arrive(0);
}

/** Painel aberto sem lote: só as contagens. */
export const loadStatus = refreshStatus;

async function arrive(i: number): Promise<void> {
  train.index = i;
  train.card = null;
  const item = train.items[i];
  if (!item) return;
  stopPreview();
  pause();
  const [, card] = await Promise.all([loadWaveform(item.row.id), ipc.genreTrainCard(item.row.id).catch(() => null)]);
  if (current()?.row.id !== item.row.id) return;
  train.card = card;
  for (const next of train.items.slice(i + 1, i + 1 + PREFETCH)) void ipc.trackWaveform(next.row.id).catch(() => {});
  if (train.autoplay && wave.data) {
    seek(wave.data.durationMs * PREVIEW_START);
    await togglePlay();
  }
}

/** Fim do lote: refaz o modelo e mostra quanto o acerto mudou. */
async function finishBatch(): Promise<void> {
  stopPreview();
  pause();
  train.done = true;
  train.refreshing = true;
  try {
    train.status = await ipc.genreModelRefresh();
  } catch {
    await refreshStatus();
  } finally {
    train.refreshing = false;
  }
}

/** Pontos de acerto ganhos neste lote (pode ser negativo); `null` até o modelo ser refeito. */
export function gain(): number | null {
  if (!train.done || train.refreshing || train.base == null || !train.status) return null;
  return Math.round((train.status.accuracy - train.base) * 100);
}

/** `acted`: houve edição no histórico (o desfazer a reverte); `counted`: a decisão ensinou o app. */
function advance(acted: boolean, counted = acted): void {
  const item = current();
  if (!item) return;
  trail.push({ acted, id: item.row.id });
  if (counted) train.decided++;
  if (train.index < train.items.length - 1) void arrive(train.index + 1);
  else void finishBatch();
  void refreshStatus();
}

/** Escolhe o gênero da faixa: o que ela já tem (ainda sem aval) vira "Está certo"; outro corrige. */
export async function chooseGenre(name: string): Promise<void> {
  const row = current()?.row;
  const value = name.trim();
  if (!row || !value) return;
  let edited = true;
  if (row.genre?.toLowerCase() === value.toLowerCase()) {
    edited = row.genre_state !== 'confirmed';
    if (edited) await confirmGenres([row.id], 'garimpo');
  } else {
    await applyEdits([{ field: 'genre', value }], [row.id], 'garimpo');
  }
  train.last = row.id;
  // Diz qual gênero ficou na faixa (o do palpite, o digitado ou o que já tinha) e dá o desfazer.
  toast(t('train-chosen', { genre: labelOf(row.genre?.toLowerCase() === value.toLowerCase() ? row.genre : value) }), 'info', {
    label: t('action-undo'),
    run: undoLast,
  });
  advance(edited, true);
}

/** `Enter`: aceita o palpite do app; sem palpite, confirma o gênero atual. */
export async function acceptGuess(): Promise<void> {
  const row = current()?.row;
  const guess = train.card?.guess ?? current()?.guess ?? null;
  if (!row) return;
  if (guess) return chooseGenre(guess.genre);
  if (row.genre) return chooseGenre(row.genre);
}

/** `C`: o gênero atual está certo, mesmo que o app palpite outro. */
export async function keepCurrent(): Promise<void> {
  const row = current()?.row;
  if (row?.genre) await chooseGenre(row.genre);
}

/** `A`: amplo demais. O gênero fica duvidoso (não ensina) para ser refinado depois. */
export async function markBroad(): Promise<void> {
  const row = current()?.row;
  if (!row?.genre) return;
  const edited = row.genre_state !== 'doubtful';
  if (edited) await doubtGenres([row.id], 'garimpo');
  advance(edited, true);
}

/** `S`: não sei. Nada muda, e a faixa não volta neste lote. */
export function skip(): void {
  const row = current()?.row;
  if (row && !train.skipped.includes(row.id)) train.skipped.push(row.id);
  advance(false);
}

/** Desfaz o último passo (edição e/ou pulo) e volta para a faixa anterior. */
export async function undoLast(): Promise<void> {
  const step = trail.pop();
  if (!step) return;
  if (step.acted) {
    await undo();
    train.decided = Math.max(0, train.decided - 1);
  } else {
    train.skipped = train.skipped.filter((id) => id !== step.id);
  }
  train.done = false;
  const back = train.items.findIndex((it) => it.row.id === step.id);
  if (back >= 0) await arrive(back);
}

/** "Tirar a última faixa do treino": o gênero continua, mas ela deixa de ensinar o app. */
export async function untrainLast(): Promise<void> {
  if (train.last == null) return;
  await untrainGenres([train.last]);
  train.last = null;
  await refreshStatus();
}

/** "Esquecer treino deste gênero": as confirmadas nele voltam a "do arquivo". */
export async function forgetGenre(id: number): Promise<void> {
  await forgetGenreTraining(id);
  await refreshStatus();
}

/** "Atualizar modelo" sem esperar o fim do lote. */
export async function refreshModel(): Promise<void> {
  train.refreshing = true;
  try {
    train.status = await ipc.genreModelRefresh();
  } finally {
    train.refreshing = false;
  }
}

export function leave(): void {
  stopPreview();
  pause();
}
