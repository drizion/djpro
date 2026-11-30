/** A tecla "primeiro tempo aqui": ' (à esquerda do 1 no teclado ABNT2). `Backquote` é a posição
 *  física dessa tecla; o texto cobre layouts em que ela vem como ' ou `. */
export function isFirstBeatKey(e: Pick<KeyboardEvent, 'code' | 'key' | 'shiftKey' | 'altKey' | 'ctrlKey' | 'metaKey'>): boolean {
  if (e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return false;
  return e.code === 'Backquote' || e.key === "'" || e.key === '`';
}
