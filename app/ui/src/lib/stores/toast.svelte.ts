/** Notificações discretas no canto da tela (ex.: "Desfeito: …" com botão Refazer, spec §4.4.2). */
export type ToastAction = { label: string; run: () => void | Promise<void> };
export type Toast = { id: number; text: string; tone: 'info' | 'error'; action?: ToastAction };

export const toasts = $state<{ list: Toast[] }>({ list: [] });

let next = 1;

export function toast(text: string, tone: Toast['tone'] = 'info', action?: ToastAction): void {
  const id = next++;
  toasts.list = [...toasts.list.slice(-2), { id, text, tone, action }];
  setTimeout(() => dismiss(id), tone === 'error' ? 7000 : 4500);
}

export function dismiss(id: number): void {
  toasts.list = toasts.list.filter((t) => t.id !== id);
}
