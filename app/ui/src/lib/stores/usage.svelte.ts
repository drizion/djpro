/**
 * Contagem anônima de uso (backend: `src-tauri/src/usage.rs`). O DJ escolhe no passeio de
 * boas-vindas e pode mudar em Ajustes. Sem escolha, nada é enviado.
 */
import { ipc, type UsageState } from '../ipc';

export const usage = $state<{ loaded: boolean; available: boolean; consent: UsageState['consent'] }>({
  loaded: false,
  available: false,
  consent: 'unset',
});

export async function loadUsage(): Promise<void> {
  try {
    const s = await ipc.usageState();
    usage.available = s.available;
    usage.consent = s.consent;
  } catch {
    usage.available = false;
  }
  usage.loaded = true;
}

export async function setUsage(enabled: boolean): Promise<void> {
  usage.consent = enabled ? 'on' : 'off';
  try {
    await ipc.usageSet(enabled);
  } catch {
    /* a escolha vale na próxima abertura; nada a avisar */
  }
}
