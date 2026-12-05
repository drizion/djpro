/** Menu de contexto aberto (um por vez). Quem abre: `showMenu`; a tela é `ContextMenu.svelte`. */
import type { MenuItem } from '../contextmenu';

export const menu = $state<{ open: boolean; x: number; y: number; items: MenuItem[] }>({
  open: false,
  x: 0,
  y: 0,
  items: [],
});

export function openMenuAt(x: number, y: number, items: MenuItem[]): void {
  if (!items.length) return;
  menu.items = items;
  menu.x = x;
  menu.y = y;
  menu.open = true;
}

/** Atende ao evento `contextmenu`: tira o menu do navegador e mostra o do app. */
export function showMenu(e: MouseEvent, items: MenuItem[]): void {
  e.preventDefault();
  openMenuAt(e.clientX, e.clientY, items);
}

export function closeMenu(): void {
  menu.open = false;
}
