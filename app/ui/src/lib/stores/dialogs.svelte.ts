/** Diálogos da biblioteca que mais de um lugar abre (botões, atalhos e menus de contexto). */
import type { TrackRow } from '../ipc';

export const dialogs = $state<{ history: TrackRow | null; genres: boolean; similar: TrackRow[] | null }>({
  history: null,
  genres: false,
  similar: null,
});
