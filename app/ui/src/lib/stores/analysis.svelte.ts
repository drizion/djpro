/**
 * Análise do som das faixas (assinatura, spec §7.4, e timbre, §7.6). É ela que permite achar
 * músicas parecidas e a mesma música em outros formatos, e melhora as sugestões de gênero.
 *
 * A escolha "analisar sozinho as faixas novas" fica neste computador (localStorage), como o
 * tamanho dos painéis. Sem escolha (`auto === null`) nada roda sozinho: o DJ é perguntado na
 * primeira vez que pede "Parecidas".
 */
import { ipc, isIpcError, onSignatureEvents } from '../ipc';
import { tError } from '../i18n';
import { enqueue, isBusy } from './jobs.svelte';
import { toast } from './toast.svelte';

const AUTO_KEY = 'djpro.autoAnalyze';

function loadAuto(): boolean | null {
  try {
    const v = localStorage.getItem(AUTO_KEY);
    return v === 'on' ? true : v === 'off' ? false : null;
  } catch {
    return null;
  }
}

export const analysis = $state<{
  /** `true` = analisa as faixas novas sozinho; `false` = só quando o DJ pedir; `null` = não escolheu. */
  auto: boolean | null;
  /** Andamento da análise em curso, ou `null` se não há nenhuma. */
  progress: { done: number; total: number } | null;
  /** Sobe a cada análise concluída: quem mostra resultados depende dela para recarregar. */
  finished: number;
}>({ auto: loadAuto(), progress: null, finished: 0 });

let unlisten: (() => void) | null = null;
let listening: Promise<void> | null = null;

/** Liga os eventos do backend uma vez só. */
function ensureListening(): Promise<void> {
  listening ??= onSignatureEvents({
    progress: (p) => {
      analysis.progress = { done: p.done, total: p.total ?? 0 };
    },
    done: () => {
      analysis.progress = null;
      analysis.finished += 1;
    },
    failed: (e) => {
      analysis.progress = null;
      analysis.finished += 1;
      toast(tError(e.code), 'error');
    },
  }).then((off) => {
    unlisten = off;
  });
  return listening;
}

/** Para de ouvir os eventos (testes). */
export function stopListening(): void {
  unlisten?.();
  unlisten = null;
  listening = null;
}

/**
 * Começa a análise. `sources` limita a algumas pastas da biblioteca (ids de `foldersList`); sem
 * ele analisa todas. Com `quiet`, falhas não viram aviso (início automático, sem o DJ pedir).
 */
export async function startAnalysis(sources?: number[], quiet = false): Promise<void> {
  await ensureListening();
  if (analysis.progress || isBusy('signature')) return;
  try {
    // Entra na fila de processos pesados: começa já ou quando o anterior terminar.
    await enqueue('signature', async () => {
      analysis.progress = { done: 0, total: 0 };
      try {
        await ipc.signatureStart(sources);
      } catch (e) {
        // "scan-running": já há uma análise em curso, então o andamento segue pelos eventos.
        if (!(isIpcError(e) && e.code === 'scan-running')) analysis.progress = null;
        throw e;
      }
    });
  } catch (e) {
    // "scan-running": já há uma análise em curso; o andamento chega pelos eventos.
    if (isIpcError(e) && e.code === 'scan-running') return;
    if (!quiet) toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
  }
}

export function cancelAnalysis(): void {
  void ipc.signatureCancel();
}

/** Guarda a escolha de analisar sozinho as faixas novas. */
export function setAutoAnalyze(on: boolean): void {
  analysis.auto = on;
  try {
    localStorage.setItem(AUTO_KEY, on ? 'on' : 'off');
  } catch {
    /* sem armazenamento: vale só nesta sessão */
  }
}

/** Depois de entrarem faixas novas (escaneamento, abertura da biblioteca): analisa se o DJ deixou ligado. */
export function maybeAutoAnalyze(): void {
  if (analysis.auto === true) void startAnalysis(undefined, true);
}
