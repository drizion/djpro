/** Pesos da similaridade (spec §7.6), guardados neste computador e usados pelo painel e pelo diálogo. */
import type { SimilarWeights } from './ipc';

const STORE = 'djpro.similarWeights';
export const DEFAULT_WEIGHTS: SimilarWeights = { timbre: 1, bpm: 0.5, key: 0.3 };

export function loadWeights(): SimilarWeights {
  try {
    const w = JSON.parse(localStorage.getItem(STORE) ?? 'null') as Partial<SimilarWeights> | null;
    return { ...DEFAULT_WEIGHTS, ...(w ?? {}) };
  } catch {
    return { ...DEFAULT_WEIGHTS };
  }
}

export function saveWeights(w: SimilarWeights): void {
  localStorage.setItem(STORE, JSON.stringify(w));
}
