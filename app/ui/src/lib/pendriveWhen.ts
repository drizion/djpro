/** Quando foi a última aplicação no pendrive, em partes para a UI traduzir ("hoje 22:10"). */
export type WhenParts =
  | { kind: 'today' | 'yesterday'; time: string }
  | { kind: 'date'; date: string; time: string | null };

const two = (n: number): string => String(n).padStart(2, '0');
const dayKey = (d: Date): number => d.getFullYear() * 10000 + (d.getMonth() + 1) * 100 + d.getDate();

/**
 * `value` vem do registro do app: instante UTC (`AAAA-MM-DDTHH:MM:SSZ`) ou, em registros antigos,
 * só a data (`AAAA-MM-DD`, sem hora). Devolve `null` se não for nenhum dos dois.
 */
export function whenParts(value: string, now: Date = new Date()): WhenParts | null {
  if (/^\d{4}-\d{2}-\d{2}$/.test(value)) return { kind: 'date', date: value, time: null };
  if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?Z$/.test(value)) return null;
  const at = new Date(value);
  if (Number.isNaN(at.getTime())) return null;
  const time = `${two(at.getHours())}:${two(at.getMinutes())}`;
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  if (dayKey(at) === dayKey(now)) return { kind: 'today', time };
  if (dayKey(at) === dayKey(yesterday)) return { kind: 'yesterday', time };
  const date = `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`;
  return { kind: 'date', date, time };
}
