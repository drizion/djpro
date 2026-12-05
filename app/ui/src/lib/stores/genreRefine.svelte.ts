/**
 * Fila Refinar (spec §11.2.8): faixas que já são da família ("Funk"), mas ainda sem estilo. O app
 * propõe o estilo; o DJ aceita com um toque ou escolhe outro. Cada decisão entra no histórico.
 */
import { ipc, type RefineItem, type RefineQueue } from '../ipc';
import { applyEdits } from './library.svelte';
import { loadWaveform, pause, seek, togglePlay, wave } from './waveform.svelte';

/** Confiança a partir da qual "aceitar todas" considera o palpite. */
export const ACCEPT_ALL = 0.7;

export const refine = $state({
  queue: null as RefineQueue | null,
  loading: false,
  /** Só esta família (id); null = todas. */
  family: null as number | null,
  /** Amostra tocando (id da faixa). */
  sample: null as number | null,
});

export async function loadQueue(): Promise<void> {
  refine.loading = !refine.queue;
  try {
    refine.queue = await ipc.genreRefineQueue(refine.family);
  } finally {
    refine.loading = false;
  }
}

export async function setFamily(id: number | null): Promise<void> {
  refine.family = id;
  await loadQueue();
}

/** Palpites que "aceitar todas" vai aplicar. */
export const confident = (): RefineItem[] =>
  (refine.queue?.items ?? []).filter((i) => i.guess && i.guess.has_styles && i.guess.confidence >= ACCEPT_ALL);

/** Põe a faixa no estilo escolhido (e a confirma). A fila se refaz pelo histórico. */
export async function setStyle(item: RefineItem, style: string): Promise<void> {
  stopSample();
  await applyEdits([{ field: 'genre', value: style }], [item.row.id], 'garimpo');
}

export const accept = (item: RefineItem): Promise<void> => (item.guess ? setStyle(item, item.guess.genre) : Promise.resolve());

/** Aceita o palpite de cada faixa confiante, agrupando por estilo para gravar poucas ações. */
export async function acceptAll(): Promise<void> {
  const byStyle = new Map<string, number[]>();
  for (const i of confident()) {
    const style = i.guess!.genre;
    byStyle.set(style, [...(byStyle.get(style) ?? []), i.row.id]);
  }
  stopSample();
  for (const [style, ids] of byStyle) await applyEdits([{ field: 'genre', value: style }], ids, 'garimpo');
}

/** Toca ou pausa a amostra de uma faixa (a partir de 30% da duração). */
export async function playSample(id: number): Promise<void> {
  if (refine.sample === id) {
    await togglePlay();
    return;
  }
  pause();
  refine.sample = id;
  await loadWaveform(id);
  if (refine.sample !== id || !wave.data) return;
  seek(wave.data.durationMs * 0.3);
  await togglePlay();
}

export function stopSample(): void {
  if (refine.sample != null) pause();
  refine.sample = null;
}
