/** Estado do painel de waveform: faixa carregada, posição do playhead e zoom (spec §10.7.1). */
import { ipc, isIpcError } from '../ipc';
import type { Waveform } from '../waveform';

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

let generation = 0;

/** Carrega a waveform da faixa (ou limpa o painel com `null`). */
export async function loadWaveform(id: number | null): Promise<void> {
  if (id === wave.trackId && (wave.data || wave.loading)) return;
  const mine = ++generation;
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
}

export function setZoom(seconds: number): void {
  wave.zoom = Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, seconds));
}
