/**
 * Comparar A/B nas duplicatas (spec §7.5): as versões tocam juntas, alinhadas pela fingerprint,
 * e só a escolhida sai no som. As posições são em ms; `offset` de cada versão diz onde o instante
 * `t` da primeira (a referência) cai nela: `t + offset`.
 */

/** Posição na versão a partir da posição na referência (antes do começo do arquivo, 0). */
export const toVersion = (refMs: number, offset: number): number => Math.max(0, refMs + offset);

/** Posição na referência a partir da posição tocando numa versão. */
export const toReference = (versionMs: number, offset: number): number => versionMs - offset;

/** Diferença acima da qual vale reposicionar a versão ao trocar (os players derivam um pouco). */
export const RESYNC_MS = 40;

/** Precisa reposicionar a versão `to` para acompanhar o que estava tocando em `from`? */
export function needsResync(fromMs: number, fromOffset: number, toMs: number, toOffset: number): number | null {
  const target = toVersion(toReference(fromMs, fromOffset), toOffset);
  return Math.abs(target - toMs) > RESYNC_MS ? target : null;
}

/** Próxima versão ao alternar (tecla X): volta à primeira depois da última. */
export const nextVersion = (current: number, count: number): number => (count > 0 ? (current + 1) % count : 0);

/** Letra da versão: A, B, C… */
export const versionLetter = (i: number): string => String.fromCharCode(65 + (i % 26));
