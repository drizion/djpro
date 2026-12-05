/** Passeio de boas-vindas: passos e posicionamento (lógica pura; a tela fica em `Tour.svelte`). */

export type TourStep = {
  id: string;
  /** Valores de `data-tour` a destacar; vale o primeiro que existir na tela. Vazio = cartão central. */
  targets: string[];
  titleKey: string;
  textKey: string;
  /** Mostra a escolha dos relatórios de erro (só no primeiro passo). */
  telemetry?: boolean;
};

/**
 * Só o que já funciona hoje: gêneros (gerenciar, favoritos, grupos e subgêneros), BPM, Garimpo e
 * o treino do modelo de gênero. Funções futuras não entram aqui.
 */
export const TOUR_STEPS: TourStep[] = [
  { id: 'welcome', targets: [], titleKey: 'tour-welcome-title', textKey: 'tour-welcome-text', telemetry: true },
  { id: 'genres', targets: ['genres-manage', 'genres-header'], titleKey: 'tour-genres-title', textKey: 'tour-genres-text' },
  { id: 'groups', targets: ['family-row', 'genres-header'], titleKey: 'tour-groups-title', textKey: 'tour-groups-text' },
  { id: 'bpm', targets: ['bpm'], titleKey: 'tour-bpm-title', textKey: 'tour-bpm-text' },
  { id: 'garimpo', targets: ['nav-garimpo'], titleKey: 'tour-garimpo-title', textKey: 'tour-garimpo-text' },
  { id: 'train', targets: ['nav-garimpo'], titleKey: 'tour-train-title', textKey: 'tour-train-text' },
  { id: 'done', targets: [], titleKey: 'tour-done-title', textKey: 'tour-done-text' },
];

/** Muda quando o passeio ganha passos novos que valem mostrar de novo a quem já viu. */
export const TOUR_VERSION = '1';

export function isSeen(stored: string | null): boolean {
  return stored === TOUR_VERSION;
}

export type Rect = { left: number; top: number; width: number; height: number };

/**
 * Onde pôr o cartão: embaixo do destaque, ou em cima se não couber, sempre dentro da janela.
 * Sem destaque, centralizado.
 */
export function cardPosition(
  target: Rect | null,
  view: { width: number; height: number },
  card: { width: number; height: number },
  gap = 14,
  margin = 12,
): { left: number; top: number } {
  const clamp = (v: number, min: number, max: number): number => Math.max(min, Math.min(v, Math.max(min, max)));
  if (!target) {
    return { left: Math.round((view.width - card.width) / 2), top: Math.round((view.height - card.height) / 2) };
  }
  const left = clamp(target.left, margin, view.width - card.width - margin);
  const below = target.top + target.height + gap;
  if (below + card.height <= view.height - margin) return { left, top: below };
  const above = target.top - gap - card.height;
  if (above >= margin) return { left, top: above };
  // Destaque ocupa a altura toda: o cartão vai ao lado.
  const right = target.left + target.width + gap;
  const side = right + card.width <= view.width - margin ? right : target.left - gap - card.width;
  return { left: clamp(side, margin, view.width - card.width - margin), top: clamp(target.top, margin, view.height - card.height - margin) };
}
