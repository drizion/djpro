/**
 * Estado da área de trabalho aberta (Svelte 5 runes).
 * Padrão de store: um objeto `$state` exportado + funções que fazem IPC e atualizam o estado.
 */
import { open, save } from '@tauri-apps/plugin-dialog';
import { ipc, isIpcError, type FolderPreview, type WorkspaceDto } from '../ipc';
import { t, tError } from '../i18n';
import { parseRecents, withRecent, withoutRecent, type Recent } from '../recents';
import { clearDuplicatesCache } from './duplicatesCache';
import { go } from './router.svelte';
import { startScan } from './scan.svelte';
import { toast } from './toast.svelte';

export const workspace = $state<{
  current: WorkspaceDto | null;
  error: string | null;
  /** Prévia por caminho absoluto da pasta; `null` enquanto conta. */
  previews: Record<string, FolderPreview | null>;
}>({ current: null, error: null, previews: {} });

const RECENTS_KEY = 'djpro.recents';

/** Áreas abertas por último, da mais recente à mais antiga (guardadas no aparelho). */
export const recents = $state<{ list: Recent[] }>({ list: parseRecents(localStorage.getItem(RECENTS_KEY)) });

function saveRecents(list: Recent[]): void {
  recents.list = list;
  localStorage.setItem(RECENTS_KEY, JSON.stringify(list));
}

export function forgetRecent(path: string): void {
  saveRecents(withoutRecent(recents.list, path));
}

const FILTER = [{ name: 'DJPro', extensions: ['djpro'] }];

function fail(e: unknown): void {
  workspace.error = isIpcError(e) ? tError(e.code) : tError('desconhecido');
  console.error(e);
}

async function run(action: () => Promise<WorkspaceDto>): Promise<boolean> {
  try {
    workspace.error = null;
    workspace.current = await action();
    // Outra área de trabalho: as duplicatas guardadas eram da anterior.
    clearDuplicatesCache();
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

export async function createWorkspace(): Promise<void> {
  const file = await save({ filters: FILTER, defaultPath: 'Minha área.djpro' });
  if (!file) return;
  const name = file.split(/[\\/]/).pop()?.replace(/\.djpro$/i, '') ?? 'DJPro';
  if (await run(() => ipc.workspaceCreate(file, name))) {
    saveRecents(withRecent(recents.list, file, Date.now()));
    go('wizard-folder');
  }
}

export async function openWorkspace(): Promise<void> {
  const file = await open({ filters: FILTER, multiple: false, directory: false });
  if (typeof file !== 'string') return;
  await openPath(file);
}

/** Abre a área de trabalho de um caminho (a lista de recentes e o seletor usam isto). */
export async function openPath(file: string): Promise<void> {
  if (await run(() => ipc.workspaceOpen(file))) {
    saveRecents(withRecent(recents.list, file, Date.now()));
    go('library');
  }
}

/** Caminho absoluto de uma fonte (relativo ao .djpro quando não é absoluto). */
export function sourceAbsolute(index: number): string {
  const ws = workspace.current;
  const src = ws?.config.sources[index];
  if (!ws || !src) return '';
  return src.absolute_hint ?? src.path;
}

/** Abre o seletor do sistema e devolve as pastas escolhidas (uma ou várias). */
async function pickFolders(): Promise<string[]> {
  const picked = await open({ directory: true, multiple: true });
  return Array.isArray(picked) ? picked : typeof picked === 'string' ? [picked] : [];
}

export async function addSourceFromDialog(): Promise<void> {
  for (const dir of await pickFolders()) await addSource(dir);
}

export async function addSource(dir: string): Promise<void> {
  if (!(await run(() => ipc.workspaceAddSource(dir)))) return;
  workspace.previews[dir] = null;
  try {
    workspace.previews[dir] = await ipc.folderPreview(dir, true);
  } catch (e) {
    fail(e);
  }
}

/** Tira a pasta pelo caminho que o banco guarda; devolve se deu certo. */
export async function removeSourceByRoot(root: string): Promise<boolean> {
  return run(() => ipc.workspaceRemoveSourceByRoot(root));
}

export async function removeSource(index: number): Promise<void> {
  const path = sourceAbsolute(index);
  if (await run(() => ipc.workspaceRemoveSource(index))) delete workspace.previews[path];
}

/** Na Biblioteca: escolhe uma pasta, junta à área e escaneia (as faixas já conhecidas são puladas). */
export async function addFolderAndScan(): Promise<void> {
  const dirs = await pickFolders();
  let added = false;
  // Cada pasta vira uma fonte própria (aparece separada na lateral); um escaneamento só.
  for (const dir of dirs) added = (await run(() => ipc.workspaceAddSource(dir))) || added;
  if (added) {
    void warnRemovable(dirs);
    await startScan();
  }
}

/** Avisa quando uma pasta recém-adicionada está num dispositivo removível (issue #104). */
async function warnRemovable(dirs: string[]): Promise<void> {
  try {
    const removable = (await ipc.projectDevices(dirs)).filter((d) => d.removable);
    if (removable.length) toast(t('devices-warn', { count: removable.length }), 'info');
  } catch {
    // Só um aviso: sem ele a pasta entra do mesmo jeito.
  }
}
