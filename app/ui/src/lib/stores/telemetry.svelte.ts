/**
 * Relatórios de erro (backend: `src-tauri/src/telemetry.rs`). O DJ escolhe na primeira abertura
 * e pode mudar em Ajustes. Sem escolha, nada é enviado.
 */
import { ipc, type TelemetryState } from '../ipc';

export const telemetry = $state<{ loaded: boolean; available: boolean; consent: TelemetryState['consent'] }>({
  loaded: false,
  available: false,
  consent: 'unset',
});

export async function loadTelemetry(): Promise<void> {
  try {
    const s = await ipc.telemetryState();
    telemetry.available = s.available;
    telemetry.consent = s.consent;
  } catch {
    telemetry.available = false;
  }
  telemetry.loaded = true;
}

export async function setTelemetry(enabled: boolean): Promise<void> {
  telemetry.consent = enabled ? 'on' : 'off';
  try {
    await ipc.telemetrySet(enabled);
  } catch {
    /* a escolha vale na próxima abertura; nada a avisar */
  }
}

const MAX_REPORTS = 10;
let reported = 0;

function report(kind: string, message: string, stack?: string): void {
  if (reported >= MAX_REPORTS) return;
  reported += 1;
  void ipc.telemetryReportFrontend(kind, message, stack ?? null).catch(() => {});
}

/** Encaminha exceções não tratadas da interface ao mesmo canal de erros do backend. */
export function installErrorHooks(): void {
  window.addEventListener('error', (e) => {
    report('window-error', e.message || 'erro desconhecido', e.error instanceof Error ? e.error.stack : undefined);
  });
  window.addEventListener('unhandledrejection', (e) => {
    const r: unknown = e.reason;
    report(
      'unhandled-rejection',
      r instanceof Error ? r.message : typeof r === 'string' ? r : 'rejeição sem mensagem',
      r instanceof Error ? r.stack : undefined,
    );
  });
}
