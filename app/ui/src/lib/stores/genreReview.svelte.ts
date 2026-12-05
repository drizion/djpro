/**
 * Revisar gêneros (spec §11.2.4): a biblioteca agrupada pelo gênero atual, com as faixas que o
 * modelo acha de outro gênero separadas por gênero sugerido. O DJ confirma o que concorda, troca
 * o que diverge e ouve amostras antes de decidir. Tudo entra no histórico (Ctrl+Z).
 */
import { ipc, type ReviewCluster, type ReviewDetail, type ReviewOverview } from '../ipc';
import { applyEdits, confirmGenres } from './library.svelte';
import { loadWaveform, pause, seek, togglePlay, wave } from './waveform.svelte';

/** Confiança a partir da qual "Trocar" já vem marcada para a faixa. */
export const PRECHECK = 0.8;

export const review = $state({
  overview: null as ReviewOverview | null,
  loading: false,
  /** Gênero aberto (id) e o detalhe dele. */
  open: null as number | null,
  detail: null as ReviewDetail | null,
  detailLoading: false,
  /** Faixas marcadas para trocar, por id. */
  picked: {} as Record<number, boolean>,
  /** Amostra tocando (id da faixa). */
  sample: null as number | null,
});

export async function loadOverview(): Promise<void> {
  // Só a primeira leitura mostra "lendo"; as seguintes trocam os números sem piscar a lista.
  review.loading = !review.overview;
  try {
    review.overview = await ipc.genreReview();
  } finally {
    review.loading = false;
  }
}

async function loadDetail(genre: number): Promise<void> {
  review.detailLoading = true;
  try {
    const detail = await ipc.genreReviewGroup(genre);
    if (review.open !== genre) return;
    review.detail = detail;
    review.picked = Object.fromEntries(
      detail.clusters.flatMap((c) => c.members.map((m) => [m.id, m.confidence >= PRECHECK] as const)),
    );
  } finally {
    review.detailLoading = false;
  }
}

/** Abre ou fecha um gênero. */
export async function toggleGroup(genre: number): Promise<void> {
  stopSample();
  if (review.open === genre) {
    review.open = null;
    review.detail = null;
    return;
  }
  review.open = genre;
  review.detail = null;
  await loadDetail(genre);
}

/** Recarrega a visão geral e o grupo aberto (depois de uma decisão ou de um desfazer). */
export async function reload(): Promise<void> {
  const open = review.open;
  await loadOverview();
  if (open != null && review.overview?.groups.some((g) => g.id === open)) await loadDetail(open);
  else {
    review.open = null;
    review.detail = null;
  }
}

export const pickedIn = (c: ReviewCluster): number[] => c.members.filter((m) => review.picked[m.id]).map((m) => m.id);

export function setPicked(ids: number[], on: boolean): void {
  for (const id of ids) review.picked[id] = on;
}

/** "Trocar N para X": as marcadas do grupo passam para o gênero sugerido (e ficam confirmadas). */
export async function swap(c: ReviewCluster): Promise<void> {
  const ids = pickedIn(c);
  if (!ids.length) return;
  stopSample();
  await applyEdits([{ field: 'genre', value: c.genre }], ids, 'garimpo');
}

/** "Confirmar estas": as sem divergência forte (só as que o app conseguiu analisar). */
export async function confirmAgree(): Promise<void> {
  const ids = review.detail?.agree ?? [];
  if (!ids.length) return;
  await confirmGenres(ids, 'garimpo');
}

/** "Está tudo certo": confirma todas as do grupo, divergentes inclusive. */
export async function confirmAll(): Promise<void> {
  const ids = review.detail?.all ?? [];
  if (!ids.length) return;
  stopSample();
  await confirmGenres(ids, 'garimpo');
}

/** Toca ou pausa a amostra de uma faixa (a partir de 30% da duração). */
export async function playSample(id: number): Promise<void> {
  if (review.sample === id) {
    await togglePlay();
    return;
  }
  pause();
  review.sample = id;
  await loadWaveform(id);
  if (review.sample !== id || !wave.data) return;
  seek(wave.data.durationMs * 0.3);
  await togglePlay();
}

export function stopSample(): void {
  if (review.sample != null) pause();
  review.sample = null;
}
