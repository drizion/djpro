/** Estado da tela de Exportação (spec §9): configuração, perfis salvos, prévia ao vivo e execução. */
import { open } from '@tauri-apps/plugin-dialog';
import { t, tError } from '../i18n';
import {
  ipc,
  isIpcError,
  type ChangeResult,
  type ExportConfig,
  type ExportDone,
  type ExportPreview,
  type ExportProfile,
  type ExportProfilePatch,
  type FolderBlock,
  type NameToken,
} from '../ipc';
import { applyChangeResult, describeChange, lib, refreshSidebar, undo } from './library.svelte';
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

type Saved = { config: ExportConfig; destination: string; profile?: number | null };

function load(): Saved {
  try {
    const raw = localStorage.getItem(STORE_KEY);
    if (raw) return JSON.parse(raw) as Saved;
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
  /** Perfis salvos na área de trabalho (spec §9.4). */
  profiles: [] as ExportProfile[],
  /** Perfil escolhido (a configuração pode ter mudado desde então). */
  profile: (saved.profile ?? null) as number | null,
});

/** Nome da raiz na prévia: a última pasta do destino. */
export const rootName = (): string =>
  exp.destination.split(/[\\/]/).filter(Boolean).at(-1) ?? t('exp-destination-placeholder');

let timer: ReturnType<typeof setTimeout> | undefined;
let generation = 0;

/** Recalcula a prévia (com debounce) e guarda a configuração. */
export function refreshPreview(): void {
  localStorage.setItem(
    STORE_KEY,
    JSON.stringify({ config: exp.config, destination: exp.destination, profile: exp.profile }),
  );
  clearTimeout(timer);
  timer = setTimeout(async () => {
    const mine = ++generation;
    exp.loading = true;
    try {
      const p = await ipc.exportPreview($state.snapshot(exp.config), rootName(), exp.destination);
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
  // O destino mudou: a prévia incremental precisa ser refeita.
  refreshPreview();
  await refreshSidebar();
}

// ---- Perfis de exportação (spec §9.4) ----

const configJson = (): string => JSON.stringify($state.snapshot(exp.config));

/** Mesma configuração, ignorando a ordem das chaves. */
function sameConfig(a: string, b: string): boolean {
  const norm = (s: string): string => {
    try {
      return JSON.stringify(JSON.parse(s), (_k, v: unknown) =>
        v && typeof v === 'object' && !Array.isArray(v)
          ? Object.fromEntries(Object.entries(v as Record<string, unknown>).sort(([x], [y]) => x.localeCompare(y)))
          : v,
      );
    } catch {
      return s;
    }
  };
  return norm(a) === norm(b);
}

export const activeProfile = (): ExportProfile | undefined => exp.profiles.find((p) => p.id === exp.profile);

/** A configuração ou o destino mudaram desde que o perfil foi salvo. */
export function profileChanged(): boolean {
  const p = activeProfile();
  return !!p && (!sameConfig(p.config, configJson()) || p.destination !== exp.destination);
}

export async function loadProfiles(): Promise<void> {
  try {
    exp.profiles = await ipc.exportProfiles();
    if (exp.profile != null && !activeProfile()) exp.profile = null;
  } catch {
    /* sem backend ou sem área aberta */
  }
}

/** Carrega a configuração e o destino de um perfil (`null` = só desmarca). */
export function selectProfile(id: number | null): void {
  exp.profile = id;
  const p = activeProfile();
  if (p) {
    try {
      exp.config = JSON.parse(p.config) as ExportConfig;
    } catch {
      /* perfil com configuração que esta versão não entende: mantém a atual */
    }
    if (p.destination) exp.destination = p.destination;
  }
  exp.result = null;
  refreshPreview();
}

function fail(e: unknown): void {
  toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
}

async function profileAction(run: () => Promise<ChangeResult>): Promise<boolean> {
  try {
    const res = await run();
    if (res.action) {
      applyChangeResult(res);
      toast(describeChange(res), 'info', { label: t('action-undo'), run: undo });
    }
    await loadProfiles();
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

/** Salva a configuração e o destino atuais como perfil novo, já escolhido. */
export async function saveProfileAs(name: string): Promise<void> {
  let id: number | null = null;
  const ok = await profileAction(async () => {
    const res = await ipc.exportProfileCreate(name, configJson(), exp.destination);
    id = res.id;
    return res;
  });
  if (ok && id != null) {
    exp.profile = id;
    refreshPreview();
  }
}

const patchProfile = (id: number, patch: ExportProfilePatch): Promise<boolean> =>
  profileAction(() => ipc.exportProfileUpdate(id, patch));

/** Grava no perfil escolhido a configuração e o destino atuais. */
export const updateProfile = (id: number): Promise<boolean> =>
  patchProfile(id, { config: configJson(), destination: exp.destination });

export const renameProfile = (id: number, name: string): Promise<boolean> => patchProfile(id, { name });

export async function deleteProfile(id: number): Promise<void> {
  if (await profileAction(() => ipc.exportProfileDelete(id))) {
    if (exp.profile === id) exp.profile = null;
    refreshPreview();
  }
}
