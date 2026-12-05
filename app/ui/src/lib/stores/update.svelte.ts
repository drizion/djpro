/**
 * Atualização do app pelas Releases do GitHub (backend: `src-tauri/src/updater.rs`).
 * O app consulta sozinho ao abrir e a cada poucas horas; o aviso aparece uma vez por versão
 * nova (o DJ pode dispensar), e Ajustes permite consultar quando quiser.
 */
import { ipc, onUpdateProgress, type UpdateInfo } from '../ipc';
import { t } from '../i18n';
import { CHECK_EVERY_MS, FIRST_CHECK_DELAY_MS, percent, wasDismissed } from '../updates';
import { toast } from './toast.svelte';

export type UpdateStatus = 'idle' | 'checking' | 'uptodate' | 'available' | 'downloading' | 'ready' | 'error';

export const upd = $state<{
  status: UpdateStatus;
  info: UpdateInfo | null;
  /** 0–100, ou `null` se o tamanho do arquivo é desconhecido. */
  progress: number | null;
  /** O aviso flutuante está visível? Dispensado, a versão continua listada em Ajustes. */
  banner: boolean;
}>({ status: 'idle', info: null, progress: null, banner: false });

const DISMISSED = 'djpro.update.dismissed';
let started = false;

/** Consulta o GitHub. `manual` mostra o resultado mesmo quando não há nada novo. */
export async function checkForUpdates(manual = false): Promise<void> {
  if (['checking', 'downloading', 'ready'].includes(upd.status)) return;
  upd.status = 'checking';
  try {
    const info = await ipc.updateCheck();
    upd.info = info;
    if (!info) {
      upd.status = 'uptodate';
      upd.banner = false;
      if (manual) toast(t('update-uptodate'));
      return;
    }
    upd.status = 'available';
    upd.banner = manual || !wasDismissed(localStorage.getItem(DISMISSED), info.version);
  } catch {
    upd.status = 'error';
    // Sem internet é comum; só a consulta pedida pelo DJ reclama.
    if (manual) toast(t('update-check-failed'), 'error');
  }
}

/** Baixa e instala. No Windows o instalador fecha o app; nos demais sistemas pede o reinício. */
export async function installUpdate(): Promise<void> {
  if (upd.status !== 'available' || !upd.info?.can_install) return;
  upd.status = 'downloading';
  upd.progress = 0;
  const stop = await onUpdateProgress((p) => (upd.progress = percent(p.downloaded, p.total)));
  try {
    await ipc.updateInstall();
    upd.status = 'ready';
    upd.progress = 100;
  } catch {
    upd.status = 'available';
    toast(t('update-install-failed'), 'error');
  } finally {
    stop();
  }
}

export function restartApp(): void {
  void ipc.updateRestart();
}

export function openReleases(): void {
  void ipc.updateOpenReleases();
}

/** "Depois": esconde o aviso e não o repete para esta versão. */
export function dismissUpdate(): void {
  if (upd.info) localStorage.setItem(DISMISSED, upd.info.version);
  upd.banner = false;
}

/** Liga a consulta automática (uma vez por execução). */
export function startAutoUpdateCheck(): void {
  if (started) return;
  started = true;
  setTimeout(() => void checkForUpdates(), FIRST_CHECK_DELAY_MS);
  setInterval(() => void checkForUpdates(), CHECK_EVERY_MS);
}
