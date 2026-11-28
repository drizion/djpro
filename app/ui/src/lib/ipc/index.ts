/**
 * Camada IPC tipada: único lugar da UI que chama `invoke`/`listen`.
 * Os tipos espelham os DTOs de `app/src-tauri/src/{commands,scan}.rs`.
 * TODO(fase-1): gerar automaticamente a partir do Rust (ts-rs, feature `ts` do djpro-core).
 */
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type IpcError = { code: string; detail: string };

export type AudioFormat = 'wav' | 'aiff' | 'flac' | 'mp3' | 'm4a' | 'ogg';

export type SourceConfig = {
  path: string;
  absolute_hint: string | null;
  recursive: boolean;
  include: AudioFormat[];
  exclude_globs: string[];
};

export type WorkspaceConfig = {
  workspace: {
    format_version: number;
    id: string;
    name: string;
    created_at: string;
    locale: string;
    theme: string;
  };
  sources: SourceConfig[];
  conversion: { preset: string; apply_to: AudioFormat[]; keep_original: boolean };
  genres: { favorites: string[] };
  modules: Record<string, unknown>;
};

export type WorkspaceDto = { file: string; config: WorkspaceConfig };
export type AppInfo = { version: string; locale: string };
export type IntegrationDto = { id: string; name: string; available: boolean };
export type FolderPreview = { audio_files: number; bytes: number };

export type JobProgress = { done: number; total: number | null; stage_key: string };

export type ScanReport = {
  found: number;
  new_or_changed: number;
  unchanged: number;
  missing: number;
  unreadable: number;
  unreachable_sources: string[];
  canceled: boolean;
  elapsed_ms: number;
};

export type LibraryStats = {
  total: number;
  total_bytes: number;
  by_format: [string, number][];
  missing_artist: number;
  missing_title: number;
  missing_genre: number;
  missing_bpm: number;
  low_bitrate: number;
  corrupt: number;
  missing_files: number;
  possible_duplicates: number;
};

export type ScanDone = { report: ScanReport; stats: LibraryStats };

export function isIpcError(e: unknown): e is IpcError {
  return typeof e === 'object' && e !== null && 'code' in e;
}

export const ipc = {
  appInfo: () => invoke<AppInfo>('app_info'),
  workspaceCreate: (file: string, name: string) =>
    invoke<WorkspaceDto>('workspace_create', { file, name }),
  workspaceOpen: (file: string) => invoke<WorkspaceDto>('workspace_open', { file }),
  workspaceCurrent: () => invoke<WorkspaceDto | null>('workspace_current'),
  workspaceAddSource: (path: string) => invoke<WorkspaceDto>('workspace_add_source', { path }),
  workspaceRemoveSource: (index: number) =>
    invoke<WorkspaceDto>('workspace_remove_source', { index }),
  folderPreview: (path: string, recursive: boolean) =>
    invoke<FolderPreview>('folder_preview', { path, recursive }),
  integrationsList: () => invoke<IntegrationDto[]>('integrations_list'),
  scanStart: () => invoke<void>('scan_start'),
  scanCancel: () => invoke<void>('scan_cancel'),
  libraryStats: () => invoke<LibraryStats>('library_stats'),
};

/** Eventos do escaneamento. Devolve uma função que remove todos os ouvintes. */
export async function onScanEvents(handlers: {
  progress: (p: JobProgress) => void;
  done: (d: ScanDone) => void;
  failed: (e: IpcError) => void;
}): Promise<UnlistenFn> {
  const offs = await Promise.all([
    listen<JobProgress>('scan://progress', (e) => handlers.progress(e.payload)),
    listen<ScanDone>('scan://done', (e) => handlers.done(e.payload)),
    listen<IpcError>('scan://failed', (e) => handlers.failed(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}
