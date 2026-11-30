/**
 * Layout da Biblioteca: largura/altura dos painéis e o que está visível. O usuário
 * redimensiona arrastando as divisórias e oculta painéis pela barra de ferramentas; a
 * escolha fica salva no aparelho. Todos os tamanhos respeitam limites mínimos e máximos.
 */
const KEY = 'djpro.layout';

export const LIMITS = {
  sidebar: { min: 150, max: 360, def: 216 },
  inspector: { min: 260, max: 560, def: 316 },
  /** Altura do detalhe da waveform (o resto do painel tem altura fixa). */
  waveDetail: { min: 48, max: 320, def: 112 },
  /** A coluna central (tabela) nunca fica menor que isto. */
  mainMin: 420,
} as const;

export type Panel = 'sidebar' | 'inspector' | 'wave';

type Saved = {
  sidebar: number;
  inspector: number;
  waveDetail: number;
  show: Record<Panel, boolean>;
};

const defaults = (): Saved => ({
  sidebar: LIMITS.sidebar.def,
  inspector: LIMITS.inspector.def,
  waveDetail: LIMITS.waveDetail.def,
  show: { sidebar: true, inspector: true, wave: true },
});

export const clamp = (v: number, min: number, max: number): number => Math.max(min, Math.min(max, v));

function load(): Saved {
  const d = defaults();
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return d;
    const s = JSON.parse(raw) as Partial<Saved>;
    const num = (v: unknown, lim: { min: number; max: number }, fb: number): number =>
      typeof v === 'number' && Number.isFinite(v) ? clamp(v, lim.min, lim.max) : fb;
    return {
      sidebar: num(s.sidebar, LIMITS.sidebar, d.sidebar),
      inspector: num(s.inspector, LIMITS.inspector, d.inspector),
      waveDetail: num(s.waveDetail, LIMITS.waveDetail, d.waveDetail),
      show: {
        sidebar: s.show?.sidebar !== false,
        inspector: s.show?.inspector !== false,
        wave: s.show?.wave !== false,
      },
    };
  } catch {
    return d; // configuração corrompida: volta ao padrão
  }
}

export const layout = $state<Saved>(load());

function save(): void {
  try {
    localStorage.setItem(KEY, JSON.stringify($state.snapshot(layout)));
  } catch {
    /* sem armazenamento: vale só nesta sessão */
  }
}

/** Maior largura que `panel` pode ter sem deixar a coluna central abaixo do mínimo. */
export function maxWidth(panel: 'sidebar' | 'inspector', total: number): number {
  const other = panel === 'sidebar' ? layout.inspector : layout.sidebar;
  const otherShown = panel === 'sidebar' ? layout.show.inspector : layout.show.sidebar;
  const room = total - LIMITS.mainMin - (otherShown ? other + DIVIDER : 0) - DIVIDER;
  return clamp(room, LIMITS[panel].min, LIMITS[panel].max);
}

/** Largura de cada divisória. */
export const DIVIDER = 6;

export function setWidth(panel: 'sidebar' | 'inspector', value: number, total: number): void {
  layout[panel] = Math.round(clamp(value, LIMITS[panel].min, maxWidth(panel, total)));
  save();
}

export function setWaveDetail(value: number): void {
  layout.waveDetail = Math.round(clamp(value, LIMITS.waveDetail.min, LIMITS.waveDetail.max));
  save();
}

export function toggle(panel: Panel): void {
  layout.show[panel] = !layout.show[panel];
  save();
}

export function resetLayout(): void {
  Object.assign(layout, defaults());
  save();
}

/** Janela encolheu: reduz os painéis laterais até a coluna central caber. */
export function fit(total: number): void {
  for (const p of ['inspector', 'sidebar'] as const) {
    const max = maxWidth(p, total);
    if (layout[p] > max) layout[p] = max;
  }
}
