/**
 * Fila de processos: única fonte da verdade, no front, de tudo o que roda em segundo plano
 * (escaneamento, BPM, tom, energia, assinatura, conversão, exportação, tags, capas, pendrive).
 *
 * O backend avisa cada trabalho por eventos `*://progress|done|failed`. Antes, cada tela ouvia só
 * o seu e o andamento sumia ao trocar de tela. Aqui um único ouvinte global (ligado em `App`)
 * mantém a lista; as telas atuais continuam com os próprios ouvintes e não dependem deste store.
 */
import {
  ipc,
  onArtworkDone,
  onArtworkProgress,
  onBpmEvents,
  onConvertEvents,
  onEnergyEvents,
  onExportEvents,
  onKeyEvents,
  onPendriveEvents,
  onScanEvents,
  onSignatureEvents,
  onTagsProgress,
  type JobProgress,
  type WriteReport,
} from '../ipc';
import type { Screen } from './router.svelte';

export type JobKind =
  | 'scan'
  | 'bpm'
  | 'key'
  | 'energy'
  | 'signature'
  | 'convert'
  | 'export'
  | 'tags'
  | 'artwork'
  | 'pendrive-plan'
  | 'pendrive-apply';

export type JobStatus = 'running' | 'done' | 'canceled' | 'failed';

/** Texto traduzível: a chave vai para `t()` na tela, nunca o texto pronto. */
export type JobText = { key: string; args?: Record<string, number | string> };

export type Job = {
  id: number;
  kind: JobKind;
  status: JobStatus;
  done: number;
  /** `null` enquanto o total ainda não é conhecido (barra indeterminada). */
  total: number | null;
  stage: JobText | null;
  /** Detalhe solto vindo do backend (ex.: arquivo sendo gravado). Não é traduzido. */
  detail: string | null;
  startedAt: number;
  endedAt: number | null;
  /** O usuário pediu para parar e o backend ainda não terminou. */
  canceling: boolean;
  summary: JobText | null;
  /** Itens que falharam dentro de um trabalho que terminou. */
  failures: number;
  /** Código de erro (`IpcError.code`) quando o trabalho inteiro falhou. */
  error: string | null;
};

/** Quantos trabalhos terminados ficam na lista até o usuário dispensar. */
export const MAX_FINISHED = 20;

export const jobs = $state<{ list: Job[] }>({ list: [] });

type Meta = {
  /** Chave do nome do trabalho em `fila.ftl`. */
  name: string;
  /** Tela onde o trabalho é configurado e o resultado é tratado. */
  screen: Screen;
  /** Comando de cancelamento do backend, quando existe. */
  cancel: (() => Promise<unknown>) | null;
};

const META: Record<JobKind, Meta> = {
  scan: { name: 'queue-job-scan', screen: 'library', cancel: () => ipc.scanCancel() },
  bpm: { name: 'queue-job-bpm', screen: 'library', cancel: () => ipc.bpmCancel() },
  key: { name: 'queue-job-key', screen: 'library', cancel: () => ipc.keyCancel() },
  energy: { name: 'queue-job-energy', screen: 'library', cancel: () => ipc.energyCancel() },
  signature: { name: 'queue-job-signature', screen: 'duplicates', cancel: () => ipc.signatureCancel() },
  convert: { name: 'queue-job-convert', screen: 'conversion', cancel: () => ipc.convertCancel() },
  export: { name: 'queue-job-export', screen: 'export', cancel: () => ipc.exportCancel() },
  tags: { name: 'queue-job-tags', screen: 'library', cancel: () => ipc.tagsCancel() },
  artwork: { name: 'queue-job-artwork', screen: 'library', cancel: () => ipc.artworkCancel() },
  'pendrive-plan': { name: 'queue-job-pendrive-plan', screen: 'pendrive', cancel: () => ipc.pendriveCancel() },
  'pendrive-apply': { name: 'queue-job-pendrive-apply', screen: 'pendrive', cancel: () => ipc.pendriveCancel() },
};

export function jobName(kind: JobKind): string {
  return META[kind].name;
}

export function jobScreen(kind: JobKind): Screen {
  return META[kind].screen;
}

/** O backend sabe parar este trabalho? (Sem comando de cancelamento, a tela não mostra o botão.) */
export function canCancel(kind: JobKind): boolean {
  return META[kind].cancel !== null;
}

let nextId = 1;

/** Quantos trabalhos estão rodando agora (alimenta o indicador do menu). */
export function runningCount(): number {
  return jobs.list.filter((j) => j.status === 'running').length;
}

function running(kind: JobKind): Job | undefined {
  return jobs.list.find((j) => j.kind === kind && j.status === 'running');
}

/** O trabalho em andamento desse tipo; cria um se o primeiro aviso chegou só agora. */
function ensure(kind: JobKind): Job {
  const found = running(kind);
  if (found) return found;
  jobs.list.push({
    id: nextId++,
    kind,
    status: 'running',
    done: 0,
    total: null,
    stage: null,
    detail: null,
    startedAt: Date.now(),
    endedAt: null,
    canceling: false,
    summary: null,
    failures: 0,
    error: null,
  });
  // Devolve o item já dentro do `$state` (o proxy), para a UI enxergar as mudanças seguintes.
  return jobs.list[jobs.list.length - 1]!;
}

export function reportProgress(
  kind: JobKind,
  done: number,
  total: number | null,
  stage: JobText | null = null,
  detail: string | null = null,
): void {
  const job = ensure(kind);
  job.done = done;
  job.total = total;
  job.stage = stage ?? job.stage;
  job.detail = detail;
}

export function finishJob(
  kind: JobKind,
  status: Exclude<JobStatus, 'running'>,
  extra: { summary?: JobText | null; failures?: number; error?: string | null } = {},
): void {
  const job = ensure(kind);
  job.status = status;
  job.endedAt = Date.now();
  job.canceling = false;
  job.stage = null;
  job.detail = null;
  job.summary = extra.summary ?? null;
  job.failures = extra.failures ?? 0;
  job.error = extra.error ?? null;
  if (status === 'done' && job.total !== null) job.done = job.total;
  trim();
}

/** Mantém só os `MAX_FINISHED` terminados mais recentes. */
function trim(): void {
  const finished = jobs.list.filter((j) => j.status !== 'running');
  if (finished.length <= MAX_FINISHED) return;
  const drop = new Set(
    finished
      .sort((a, b) => (a.endedAt ?? 0) - (b.endedAt ?? 0))
      .slice(0, finished.length - MAX_FINISHED)
      .map((j) => j.id),
  );
  jobs.list = jobs.list.filter((j) => !drop.has(j.id));
}

export function dismissJob(id: number): void {
  jobs.list = jobs.list.filter((j) => j.id !== id);
}

/** Tira da lista tudo o que já terminou. */
export function clearFinished(): void {
  jobs.list = jobs.list.filter((j) => j.status === 'running');
}

/** Pede ao backend para parar. O trabalho só vira "cancelado" quando o backend avisa o fim. */
export async function cancelJob(kind: JobKind): Promise<void> {
  const job = running(kind);
  const cancel = META[kind].cancel;
  if (!job || !cancel || job.canceling) return;
  job.canceling = true;
  try {
    // `false`: o backend não tinha nada rodando (o fim se perdeu); fecha o trabalho aqui.
    if ((await cancel()) === false) finishJob(kind, 'canceled');
  } catch {
    job.canceling = false;
  }
}

/** Duração em `m:ss` (ou `h:mm:ss`), sem texto traduzível. */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** Fração concluída (0–1), ou `null` se o total ainda não é conhecido. */
export function fraction(job: Pick<Job, 'done' | 'total'>): number | null {
  if (job.total === null || job.total <= 0) return null;
  return Math.min(1, job.done / job.total);
}

// ---- Ligação com os eventos do backend ----

const stage = (p: JobProgress): JobText => ({ key: p.stage_key });
const outcome = (canceled: boolean): 'done' | 'canceled' => (canceled ? 'canceled' : 'done');

/** Tags não têm evento de fim: quem grava avisa aqui com o relatório (ou o erro). */
export function finishTags(report: WriteReport | null, error: string | null = null): void {
  if (!report) {
    finishJob('tags', 'failed', { error: error ?? 'unknown' });
    return;
  }
  finishJob('tags', outcome(report.canceled), {
    summary: { key: 'queue-done-tags', args: { count: report.written + report.unchanged } },
    failures: report.failed.length,
  });
}

let listening: Promise<void> | null = null;

/** Liga os ouvintes uma única vez (chamado ao abrir o app). Seguro chamar de novo. */
export function startJobs(): Promise<void> {
  listening ??= Promise.all([
    onScanEvents({
      progress: (p) => reportProgress('scan', p.done, p.total, stage(p)),
      done: (d) =>
        finishJob('scan', outcome(d.report.canceled), {
          summary: { key: 'queue-done-scan', args: { found: d.report.found, changed: d.report.new_or_changed } },
        }),
      failed: (e) => finishJob('scan', 'failed', { error: e.code }),
    }),
    onBpmEvents({
      progress: (p) => reportProgress('bpm', p.done, p.total),
      done: (d) =>
        finishJob('bpm', outcome(d.canceled), {
          summary: { key: 'queue-done-bpm', args: { count: d.analyzed } },
          failures: d.failed,
        }),
      failed: (e) => finishJob('bpm', 'failed', { error: e.code }),
    }),
    onKeyEvents({
      progress: (p) => reportProgress('key', p.done, p.total),
      done: (d) =>
        finishJob('key', outcome(d.canceled), {
          summary: { key: 'queue-done-key', args: { count: d.analyzed } },
          failures: d.failed,
        }),
      failed: (e) => finishJob('key', 'failed', { error: e.code }),
    }),
    onEnergyEvents({
      progress: (p) => reportProgress('energy', p.done, p.total),
      done: (d) =>
        finishJob('energy', outcome(d.canceled), {
          summary: { key: 'queue-done-energy', args: { count: d.analyzed } },
          failures: d.failed,
        }),
      failed: (e) => finishJob('energy', 'failed', { error: e.code }),
    }),
    onSignatureEvents({
      progress: (p) => reportProgress('signature', p.done, p.total),
      done: (d) =>
        finishJob('signature', outcome(d.canceled), {
          summary: { key: 'queue-done-signature', args: { count: d.computed } },
          failures: d.failed,
        }),
      failed: (e) => finishJob('signature', 'failed', { error: e.code }),
    }),
    onConvertEvents({
      progress: (p) => reportProgress('convert', p.done, p.total),
      done: (d) =>
        finishJob('convert', outcome(d.canceled), {
          summary: { key: 'queue-done-convert', args: { count: d.converted } },
          failures: d.failed.length,
        }),
      failed: (e) => finishJob('convert', 'failed', { error: e.code }),
    }),
    onExportEvents({
      progress: (p) => reportProgress('export', p.done, p.total),
      done: (d) =>
        finishJob('export', outcome(d.canceled), {
          summary: { key: 'queue-done-export', args: { copied: d.copied + d.replaced, unchanged: d.unchanged } },
          failures: d.failed.length,
        }),
      failed: (e) => finishJob('export', 'failed', { error: e.code }),
    }),
    onTagsProgress((p) => reportProgress('tags', p.done, p.total, null, p.file)),
    onArtworkProgress((p) => reportProgress('artwork', p.done, p.total)),
    onArtworkDone((d) =>
      finishJob('artwork', outcome(d.canceled), {
        summary: { key: 'queue-done-artwork', args: { found: d.found, checked: d.checked } },
      }),
    ),
    onPendriveEvents({
      progress: (p) => reportProgress('pendrive-plan', p.done, p.total, stage(p)),
      plan: (p) =>
        finishJob('pendrive-plan', 'done', {
          summary: {
            key: 'queue-done-pendrive-plan',
            args: { added: p.added, replaced: p.replaced, trash: p.trash },
          },
        }),
      applyProgress: (p) => reportProgress('pendrive-apply', p.done, p.total, { key: `pda-step-${p.phase}` }),
      applied: (a) =>
        finishJob('pendrive-apply', 'done', {
          summary: {
            key: 'queue-done-pendrive-apply',
            args: { added: a.added, replaced: a.replaced, trashed: a.trashed },
          },
        }),
      // O backend usa o mesmo aviso para a prévia e para a aplicação: vale para a que estiver rodando.
      failed: (e) => finishJob(running('pendrive-apply') ? 'pendrive-apply' : 'pendrive-plan', 'failed', { error: e.code }),
      canceled: () => finishJob(running('pendrive-apply') ? 'pendrive-apply' : 'pendrive-plan', 'canceled'),
    }),
  ])
    .then(() => undefined)
    .catch(() => undefined);
  return listening;
}
