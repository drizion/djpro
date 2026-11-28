/** Estado da tela de Exportação (spec §9): configuração, prévia ao vivo e execução. */
import { open } from '@tauri-apps/plugin-dialog';
import { t, tError } from '../i18n';
import {
  ipc,
  isIpcError,
  type ExportConfig,
  type ExportDone,
  type ExportPreview,
  type FolderBlock,
  type NameToken,
} from '../ipc';
import { lib, refreshSidebar } from './library.svelte';
import { toast } from './toast.svelte';

export const FOLDER_KINDS = ['genre', 'bpm', 'artist', 'rating', 'key', 'year', 'original', 'text'] as const;
export const NAME_KINDS = ['bpm', 'genre', 'artist', 'title', 'key', 'rating', 'year', 'version', 'sep', 'text'] as const;

export function newFolder(kind: string): FolderBlock {
  switch (kind) {
    case 'genre':
      return { kind, unknown: t('exp-unknown-genre') };
    case 'bpm':
      return { kind, size: 10, format: 'range', unknown: t('exp-unknown-bpm') };
    case 'artist':
      return { kind, unknown: t('exp-unknown-artist') };
    case 'rating':
      return { kind, unknown: t('exp-unknown-rating') };
    case 'key':
      return { kind, notation: 'camelot', unknown: t('exp-unknown-key') };
    case 'year':
      return { kind, unknown: t('exp-unknown-year') };
    case 'original':
      return { kind };
    default:
      return { kind: 'text', text: '' };
  }
}

export function newToken(kind: string): NameToken {
  switch (kind) {
    case 'bpm':
      return { kind, pad: 3, decimals: 0 };
    case 'key':
      return { kind, notation: 'camelot' };
    case 'sep':
      return { kind, text: ' - ' };
    case 'text':
      return { kind, text: '' };
    default:
      return { kind } as NameToken;
  }
}

export const defaultName = (): NameToken[] => [
  newToken('bpm'),
  newToken('sep'),
  newToken('artist'),
  newToken('sep'),
  newToken('title'),
];

/** Atalhos da spec §9.1. */
export const presets = {
  flat: () => [] as FolderBlock[],
  genre: () => [newFolder('genre')],
  bpm: () => [newFolder('bpm')],
  'genre-bpm': () => [newFolder('genre'), newFolder('bpm')],
};
export type Preset = keyof typeof presets;

const STORE_KEY = 'djpro.export';

function load(): { config: ExportConfig; destination: string } {
  try {
    const raw = localStorage.getItem(STORE_KEY);
    if (raw) return JSON.parse(raw) as { config: ExportConfig; destination: string };
  } catch {
    /* configuração corrompida: volta ao padrão */
  }
  return { config: { folders: presets['genre-bpm'](), name: defaultName() }, destination: '' };
}

const saved = load();

export const exp = $state({
  config: saved.config,
  destination: saved.destination,
  preview: null as ExportPreview | null,
  loading: false,
  progress: null as { done: number; total: number } | null,
  result: null as ExportDone | null,
});

/** Nome da raiz na prévia: a última pasta do destino. */
export const rootName = (): string =>
  exp.destination.split(/[\\/]/).filter(Boolean).at(-1) ?? t('exp-destination-placeholder');

let timer: ReturnType<typeof setTimeout> | undefined;
let generation = 0;

/** Recalcula a prévia (com debounce) e guarda a configuração. */
export function refreshPreview(): void {
  localStorage.setItem(STORE_KEY, JSON.stringify({ config: exp.config, destination: exp.destination }));
  clearTimeout(timer);
  timer = setTimeout(async () => {
    const mine = ++generation;
    exp.loading = true;
    try {
      const p = await ipc.exportPreview($state.snapshot(exp.config), rootName());
      if (mine === generation) exp.preview = p;
    } catch {
      /* sem backend ou sem área aberta */
    } finally {
      if (mine === generation) exp.loading = false;
    }
  }, 120);
}

export async function chooseDestination(): Promise<void> {
  const dir = await open({ directory: true, multiple: false });
  if (typeof dir === 'string') {
    exp.destination = dir;
    refreshPreview();
  }
}

export async function startExport(): Promise<void> {
  if (!exp.destination) return;
  exp.result = null;
  exp.progress = { done: 0, total: exp.preview?.total ?? 0 };
  try {
    await ipc.exportStart($state.snapshot(exp.config), exp.destination);
  } catch (e) {
    exp.progress = null;
    toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
  }
}

export function onExportProgress(done: number, total: number): void {
  exp.progress = { done, total };
}

export async function onExportDone(d: ExportDone): Promise<void> {
  exp.progress = null;
  exp.result = d;
  lib.canUndo = d.can_undo;
  await refreshSidebar();
}
