// Último resultado da busca de duplicatas, guardado enquanto o app está aberto: voltar à aba
// mostra os grupos na hora e a busca roda em segundo plano para conferir (spec §7.5).
import type { Duplicates } from '../ipc';

let last: Duplicates | null = null;

/** O resultado anterior, se já houve uma busca nesta sessão. */
export function cachedDuplicates(): Duplicates | null {
  return last;
}

/** Guarda o resultado novo. Devolve `false` se for igual ao anterior (nada a redesenhar). */
export function storeDuplicates(next: Duplicates): boolean {
  const same = last !== null && JSON.stringify(last) === JSON.stringify(next);
  last = next;
  return !same;
}

/** Esquece o resultado (troca de área de trabalho). */
export function clearDuplicatesCache(): void {
  last = null;
}
