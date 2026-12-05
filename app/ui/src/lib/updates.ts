/** Lógica pura do aviso de atualização (o armazenamento e o relógio são injetados). */

/** Porcentagem baixada (0–100) ou `null` se o tamanho é desconhecido. */
export function percent(downloaded: number, total: number | null): number | null {
  if (!total || total <= 0) return null;
  return Math.min(100, Math.max(0, Math.round((downloaded / total) * 100)));
}

/** Tamanho legível: "42,3 MB". */
export function megabytes(bytes: number): string {
  return `${(bytes / 1_000_000).toLocaleString('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} MB`;
}

/** O aviso automático já foi dispensado para esta versão? Uma versão mais nova avisa de novo. */
export function wasDismissed(dismissed: string | null, version: string): boolean {
  return dismissed === version;
}

/** Intervalo entre consultas automáticas enquanto o app fica aberto. */
export const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;
/** Espera após abrir o app, para a consulta não competir com a abertura da biblioteca. */
export const FIRST_CHECK_DELAY_MS = 4000;
