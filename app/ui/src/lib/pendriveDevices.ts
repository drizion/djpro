// Quais aparelhos o DJ quer atender (spec §14.2.8, "Perfil por aparelho"). Fica só neste
// computador (localStorage) e só muda o que a prévia avisa: nunca o que vai para o pendrive.

export const DEVICES_KEY = 'djpro.pendriveDevices';

/** Sem escolha salva, vale o mínimo comum: o que toca em qualquer aparelho. */
export const DEFAULT_DEVICES: readonly string[] = ['todos'];

export function loadDevices(storage: Pick<Storage, 'getItem'> = localStorage): string[] {
  try {
    const raw: unknown = JSON.parse(storage.getItem(DEVICES_KEY) ?? 'null');
    if (Array.isArray(raw) && raw.every((x) => typeof x === 'string')) return raw as string[];
  } catch {
    // JSON inválido: volta ao padrão.
  }
  return [...DEFAULT_DEVICES];
}

export function saveDevices(ids: readonly string[], storage: Pick<Storage, 'setItem'> = localStorage): void {
  storage.setItem(DEVICES_KEY, JSON.stringify(ids));
}

/** Liga ou desliga um aparelho, mantendo a ordem da tabela (`order`). */
export function toggleDevice(current: readonly string[], id: string, order: readonly string[]): string[] {
  const next = new Set(current);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return order.filter((x) => next.has(x));
}
