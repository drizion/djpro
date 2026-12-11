/** Navegação entre telas. App desktop: estado simples, sem URL. */
export type Screen = 'home' | 'wizard-folder' | 'wizard-scan' | 'wizard-result' | 'library' | 'duplicates' | 'conversion' | 'export' | 'integrations' | 'pendrive' | 'device-import' | 'garimpo' | 'train' | 'refine' | 'review' | 'settings' | 'reconnect' | 'consolidate' | 'queue';

export const router = $state<{ screen: Screen }>({ screen: 'home' });

export function go(screen: Screen): void {
  router.screen = screen;
}
