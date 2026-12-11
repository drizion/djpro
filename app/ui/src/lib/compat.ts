// Matriz de compatibilidade do Pendrive DJPro (spec §14.2.8 item 7).
// Espelho de docs/MATRIZ_COMPATIBILIDADE.md: só entra aqui o que foi visto num aparelho físico.

export type CompatResult = 'untested' | 'ok' | 'warn' | 'fail';

export type CompatDevice = {
  /** Nome do modelo, igual à matriz em `docs/`. */
  model: string;
  result: CompatResult;
  /** Firmware em que foi testado; `null` enquanto não testado. */
  firmware: string | null;
  /** Data do teste (AAAA-MM-DD); `null` enquanto não testado. */
  date: string | null;
};

const untested = (model: string): CompatDevice => ({ model, result: 'untested', firmware: null, date: null });

// Estado em 2026-12-11: nenhum aparelho testado (teste previsto para a semana de 2026-12-14).
export const COMPAT_DEVICES: CompatDevice[] = [
  untested('CDJ-2000'),
  untested('CDJ-2000NXS'),
  untested('CDJ-2000NXS2'),
  untested('CDJ-3000'),
  untested('CDJ-3000X'),
  untested('XDJ-RX2'),
  untested('XDJ-RX3'),
  untested('XDJ-RR'),
];

export function testedCount(devices: CompatDevice[] = COMPAT_DEVICES): number {
  return devices.filter((d) => d.result !== 'untested').length;
}
