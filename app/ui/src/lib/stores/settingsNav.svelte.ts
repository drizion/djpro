/** Seção aberta em Ajustes; lembrada enquanto o app está aberto. */
export type SettingsSection = 'general' | 'appearance' | 'automation' | 'experimental' | 'key';

export const settingsNav = $state<{ section: SettingsSection }>({ section: 'general' });
