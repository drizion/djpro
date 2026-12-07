/** A tecla "primeiro tempo aqui": ' (à esquerda do 1 no teclado ABNT2). `Backquote` é a posição
 *  física dessa tecla; o texto cobre layouts em que ela vem como ' ou `. */
export function isFirstBeatKey(e: Pick<KeyboardEvent, 'code' | 'key' | 'shiftKey' | 'altKey' | 'ctrlKey' | 'metaKey'>): boolean {
  if (e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return false;
  return e.code === 'Backquote' || e.key === "'" || e.key === '`';
}

/** `Shift + '`: marca o tempo 1 na batida mais próxima do cursor **sem mexer na grade** (o jeito de
 *  fazer isso com a música parada). Com Shift o texto vem como `"` (ou `~` em outros layouts). */
export function isFirstBeatKeepGridKey(
  e: Pick<KeyboardEvent, 'code' | 'key' | 'shiftKey' | 'altKey' | 'ctrlKey' | 'metaKey'>,
): boolean {
  if (!e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return false;
  return e.code === 'Backquote' || e.key === '"' || e.key === "'" || e.key === '~';
}
