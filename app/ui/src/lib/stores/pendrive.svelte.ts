/**
 * Recursos experimentais (backend: `src-tauri/src/pendrive.rs`). Todos nascem desligados; o
 * Pendrive DJPro só aparece depois que o DJ liga e confirma o aviso.
 */
import { ipc, type ExperimentalItem } from '../ipc';

export const experimental = $state<{ loaded: boolean; items: ExperimentalItem[] }>({ loaded: false, items: [] });

export async function loadExperimental(): Promise<void> {
  try {
    experimental.items = await ipc.experimentalState();
  } catch {
    experimental.items = [];
  }
  experimental.loaded = true;
}

export function isExperimentalOn(id: ExperimentalItem['id']): boolean {
  return experimental.items.some((i) => i.id === id && i.enabled);
}

export async function setExperimental(id: ExperimentalItem['id'], enabled: boolean): Promise<void> {
  await ipc.experimentalSet(id, enabled);
  await loadExperimental();
}
