/**
 * Faz o app se comportar como um programa nativo, não como uma página da web:
 * sem o menu do navegador (voltar, recarregar, inspecionar…), sem atalhos de navegador
 * (recarregar, imprimir, ver código-fonte, zoom da página) e sem arrastar imagens.
 * O clique direito mostra o menu do app (campos de texto: recortar, copiar, colar).
 */
import { tidy } from './contextmenu';
import { t } from './i18n';
import { openMenuAt } from './stores/contextMenu.svelte';

const TEXT_TYPES = new Set(['text', 'search', 'url', 'tel', 'email', 'password', 'number', '']);

type Field = HTMLInputElement | HTMLTextAreaElement;

/** O alvo é um campo em que dá para digitar ou selecionar texto? */
function fieldOf(target: EventTarget | null): Field | null {
  const el = target instanceof Element ? target.closest('input, textarea') : null;
  if (el instanceof HTMLTextAreaElement) return el;
  if (el instanceof HTMLInputElement && TEXT_TYPES.has(el.type)) return el;
  return null;
}

async function paste(el: Field): Promise<void> {
  try {
    const text = await navigator.clipboard.readText();
    el.focus();
    // `insertText` mantém o desfazer do campo e dispara `input`, que o Svelte escuta.
    if (!document.execCommand('insertText', false, text)) {
      el.setRangeText(text, el.selectionStart ?? 0, el.selectionEnd ?? 0, 'end');
      el.dispatchEvent(new Event('input', { bubbles: true }));
    }
  } catch {
    /* sem permissão para ler a área de transferência: nada a fazer */
  }
}

function fieldMenu(el: Field) {
  const selected = (el.selectionStart ?? 0) !== (el.selectionEnd ?? 0);
  const editable = !el.readOnly && !el.disabled;
  const exec = (cmd: string) => () => {
    el.focus();
    document.execCommand(cmd);
  };
  return tidy([
    editable && { label: t('menu-cut'), shortcut: 'Ctrl+X', disabled: !selected, run: exec('cut') },
    { label: t('menu-copy'), shortcut: 'Ctrl+C', disabled: !selected, run: exec('copy') },
    editable && { label: t('menu-paste'), shortcut: 'Ctrl+V', run: () => paste(el) },
    { kind: 'separator' as const },
    { label: t('menu-select-all'), shortcut: 'Ctrl+A', disabled: !el.value, run: () => (el.focus(), el.select()) },
  ]);
}

/** Atalhos de navegador que não fazem sentido num app (só em builds de produção). */
function isBrowserShortcut(e: KeyboardEvent): boolean {
  const mod = e.ctrlKey || e.metaKey;
  const k = e.key.toLowerCase();
  if (e.key === 'F5' || e.key === 'F7' || e.key === 'F3') return true;
  if (e.key === 'F12' || (mod && e.shiftKey && (k === 'i' || k === 'j' || k === 'c'))) return true;
  if (mod && !e.shiftKey && !e.altKey && ['r', 'p', 'u', 's', 'g', 'f', 'o', 'l', 'k'].includes(k)) return true;
  if (mod && e.shiftKey && k === 'r') return true;
  if (mod && ['+', '=', '-', '_', '0'].includes(e.key)) return true;
  if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) return true;
  return false;
}

export function installNativeFeel(): void {
  // Clique direito: componentes com menu próprio já chamaram `preventDefault` (e abriram o menu).
  window.addEventListener('contextmenu', (e) => {
    const handled = e.defaultPrevented;
    e.preventDefault();
    if (handled) return;
    const field = fieldOf(e.target);
    if (field) openMenuAt(e.clientX, e.clientY, fieldMenu(field));
  });

  // Zoom da página com Ctrl + roda do mouse mexeria no layout inteiro.
  window.addEventListener(
    'wheel',
    (e) => {
      if (e.ctrlKey) e.preventDefault();
    },
    { passive: false },
  );

  // Arrastar imagem ou link para fora da janela não é um recurso do app.
  window.addEventListener('dragstart', (e) => {
    if (e.target instanceof HTMLImageElement || e.target instanceof HTMLAnchorElement) e.preventDefault();
  });

  // Em desenvolvimento os atalhos do navegador ficam (recarregar, ferramentas do desenvolvedor).
  if (!import.meta.env.DEV) {
    window.addEventListener(
      'keydown',
      (e) => {
        if (isBrowserShortcut(e)) e.preventDefault();
      },
      true,
    );
  }
}
