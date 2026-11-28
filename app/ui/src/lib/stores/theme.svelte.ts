/**
 * Tema ativo e temas do usuário (spec §15.2). Os temas embutidos não mudam; o usuário
 * personaliza uma **cópia** (paleta própria), que pode exportar e importar como JSON.
 */
import { TOKENS, applyTheme, contrastIssues, isHex, isTheme, type Theme, type ThemeColors } from '../themes';
import { builtinThemes, estudioEscuro } from '../themes/builtin';

export { TOKENS, contrastIssues, isTheme };

const KEY = 'djpro.themes';

type Saved = { active: string; custom: Theme[] };

function load(): Saved {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const s = JSON.parse(raw) as Saved;
      return { active: s.active, custom: s.custom.filter(isTheme) };
    }
  } catch {
    /* configuração corrompida: volta ao padrão */
  }
  return { active: estudioEscuro.id, custom: [] };
}

export const themes = $state<Saved>(load());

export const allThemes = (): Theme[] => [...builtinThemes, ...themes.custom];
export const activeTheme = (): Theme => allThemes().find((t) => t.id === themes.active) ?? estudioEscuro;
export const isBuiltin = (id: string): boolean => builtinThemes.some((t) => t.id === id);

function save(): void {
  localStorage.setItem(KEY, JSON.stringify($state.snapshot(themes)));
}

/** Aplica o tema salvo (chamado uma vez na abertura do app). */
export function initTheme(): void {
  applyTheme(activeTheme());
}

export function setActive(id: string): void {
  themes.active = id;
  save();
  applyTheme(activeTheme());
}

let counter = 0;
const newId = (): string => `custom-${Date.now().toString(36)}-${counter++}`;

/** Cria uma paleta própria a partir de um tema e já a ativa. */
export function duplicate(from: Theme, name: string): Theme {
  const copy: Theme = structuredClone($state.snapshot(from)) as Theme;
  copy.id = newId();
  copy.name = name;
  themes.custom.push(copy);
  setActive(copy.id);
  return copy;
}

export function setColor(id: string, token: keyof ThemeColors, value: string): void {
  const t = themes.custom.find((c) => c.id === id);
  if (!t || !isHex(value)) return;
  t.colors[token] = value.toUpperCase();
  save();
  if (themes.active === id) applyTheme(activeTheme());
}

export function rename(id: string, name: string): void {
  const t = themes.custom.find((c) => c.id === id);
  if (t && name.trim()) {
    t.name = name.trim();
    save();
  }
}

export function remove(id: string): void {
  themes.custom = themes.custom.filter((c) => c.id !== id);
  if (themes.active === id) themes.active = estudioEscuro.id;
  save();
  applyTheme(activeTheme());
}

/** Paleta como texto para compartilhar (formato \`.djprotheme\`). */
export function exportTheme(t: Theme): string {
  return JSON.stringify($state.snapshot(t), null, 2);
}

/** Importa uma paleta compartilhada. Devolve `null` se o texto não for uma paleta válida. */
export function importTheme(text: string): Theme | null {
  try {
    const x = JSON.parse(text) as unknown;
    if (!isTheme(x)) return null;
    const t: Theme = { ...x, id: newId(), radius: x.radius ?? estudioEscuro.radius, font: x.font ?? estudioEscuro.font };
    themes.custom.push(t);
    setActive(t.id);
    return t;
  } catch {
    return null;
  }
}

