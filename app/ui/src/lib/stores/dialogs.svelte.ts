/** Diálogos da biblioteca que mais de um lugar abre (botões, atalhos e menus de contexto). */
import type { TrackRow } from '../ipc';

export const dialogs = $state<{ history: TrackRow | null; genres: boolean }>({ history: null, genres: false });
