/** Estado do escaneamento (spec §7), alimentado pelos eventos `scan://*` do backend. */
import {
  ipc,
  isIpcError,
  onScanEvents,
  type JobProgress,
  type LibraryStats,
  type ScanReport,
} from '../ipc';
import { tError } from '../i18n';
import { maybeAutoAnalyze } from './analysis.svelte';
import { go } from './router.svelte';

export const scan = $state<{
  status: 'idle' | 'running' | 'done' | 'failed';
  progress: JobProgress | null;
  report: ScanReport | null;
  stats: LibraryStats | null;
  error: string | null;
}>({ status: 'idle', progress: null, report: null, stats: null, error: null });

let unlisten: (() => void) | null = null;

async function ensureListening(): Promise<void> {
  if (unlisten) return;
  unlisten = await onScanEvents({
    progress: (p) => {
      scan.progress = p;
    },
    done: ({ report, stats }) => {
      scan.report = report;
      scan.stats = stats;
      scan.status = 'done';
      // Faixas novas: se o DJ deixou a análise do som automática, ela segue sozinha.
      void maybeAutoAnalyze();
      go('wizard-result');
    },
    failed: (e) => {
      scan.error = tError(e.code);
      scan.status = 'failed';
    },
  });
}

export async function startScan(): Promise<void> {
  await ensureListening();
  Object.assign(scan, { status: 'running', progress: null, report: null, error: null });
  go('wizard-scan');
  try {
    await ipc.scanStart();
  } catch (e) {
    scan.error = isIpcError(e) ? tError(e.code) : tError('desconhecido');
    scan.status = 'failed';
  }
}

export async function cancelScan(): Promise<void> {
  await ipc.scanCancel();
}

/** Fração 0–1 do progresso, ou `null` quando o total ainda é desconhecido (descoberta). */
export function fraction(p: JobProgress | null): number | null {
  if (!p || p.total === null || p.total === 0) return null;
  return Math.min(1, p.done / p.total);
}
