/** Lógica pura do menu de contexto (a tela fica em `components/ContextMenu.svelte`). */
import type { IconName } from './components/ui/Icon.svelte';

export type MenuAction = {
  kind?: 'item';
  label: string;
  icon?: IconName;
  /** Texto do atalho à direita, ex.: "Ctrl+Alt+H". Só para atalhos que existem de verdade. */
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  /** Item de destaque (ação principal do contexto). */
  primary?: boolean;
  run: () => void | Promise<void>;
};
export type MenuItem = MenuAction | { kind: 'separator' } | { kind: 'header'; label: string };

export const isAction = (i: MenuItem): i is MenuAction => i.kind === undefined || i.kind === 'item';

/** Posição do menu perto do cursor: se não cabe à direita ou embaixo, abre para o outro lado. */
export function placeMenu(
  x: number,
  y: number,
  size: { width: number; height: number },
  view: { width: number; height: number },
  margin = 8,
): { left: number; top: number } {
  let left = x;
  if (left + size.width > view.width - margin) left = x - size.width;
  let top = y;
  if (top + size.height > view.height - margin) top = y - size.height;
  return {
    left: Math.max(margin, Math.min(left, view.width - size.width - margin)),
    top: Math.max(margin, Math.min(top, view.height - size.height - margin)),
  };
}

/** Próximo item que dá para acionar, andando `dir` (±1) a partir de `from`, com volta ao início. */
export function stepIndex(items: readonly MenuItem[], from: number, dir: 1 | -1): number {
  const n = items.length;
  for (let k = 1; k <= n; k++) {
    const i = (((from + dir * k) % n) + n) % n;
    const it = items[i];
    if (it && isAction(it) && !it.disabled) return i;
  }
  return -1;
}

/** Tira separadores soltos (no início, no fim ou repetidos) e cabeçalhos sem itens depois. */
export function tidy(items: readonly (MenuItem | false | null | undefined)[]): MenuItem[] {
  const out: MenuItem[] = [];
  for (const it of items) {
    if (!it) continue;
    if (it.kind === 'separator' && (out.length === 0 || out[out.length - 1]?.kind === 'separator')) continue;
    out.push(it);
  }
  while (out.length && out[out.length - 1]?.kind === 'separator') out.pop();
  return out;
}
