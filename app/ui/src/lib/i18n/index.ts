/**
 * i18n da UI com Fluent (spec §16). Lê os MESMOS arquivos .ftl usados pelo Rust,
 * em `locales/<idioma>/` na raiz do repositório.
 *
 * Regra: nenhum texto visível escrito direto nos componentes — sempre via `t()`.
 * O script `pnpm lint:i18n` falha se uma chave usada não existir no .ftl.
 */
import { FluentBundle, FluentResource, type FluentVariable } from '@fluent/bundle';

const sources = import.meta.glob('../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

export const DEFAULT_LOCALE = 'pt-BR';

function buildBundle(locale: string): FluentBundle {
  const bundle = new FluentBundle(locale, { useIsolating: false });
  for (const [path, text] of Object.entries(sources)) {
    if (!path.includes(`/locales/${locale}/`)) continue;
    const errors = bundle.addResource(new FluentResource(text));
    if (errors.length) console.error(`[i18n] erro em ${path}`, errors);
  }
  return bundle;
}

export function availableLocales(): string[] {
  const set = new Set<string>();
  for (const path of Object.keys(sources)) {
    const m = /\/locales\/([^/]+)\//.exec(path);
    if (m?.[1]) set.add(m[1]);
  }
  return [...set].sort();
}

let bundle = buildBundle(DEFAULT_LOCALE);

export function setLocale(locale: string): void {
  bundle = buildBundle(locale);
  document.documentElement.lang = locale;
}

/** Traduz uma chave. Chave ausente devolve a própria chave (fica visível em QA). */
export function t(key: string, args?: Record<string, FluentVariable>): string {
  const msg = bundle.getMessage(key);
  if (!msg?.value) return key;
  return bundle.formatPattern(msg.value, args);
}

/** Mensagem de erro vinda do núcleo (`IpcError.code`). */
export function tError(code: string): string {
  const key = `erro-${code}`;
  return bundle.hasMessage(key) ? t(key) : t('erro-desconhecido');
}

/** Formatadores do idioma atual (números, tamanhos, datas). */
export const fmt = {
  number: (n: number) => new Intl.NumberFormat(DEFAULT_LOCALE).format(n),
  bytes(n: number): string {
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let i = 0;
    while (n >= 1024 && i < units.length - 1) {
      n /= 1024;
      i++;
    }
    return `${new Intl.NumberFormat(DEFAULT_LOCALE, { maximumFractionDigits: 1 }).format(n)} ${units[i]}`;
  },
  /** Segundos → `m:ss` ou `h:mm:ss`. */
  duration(seconds: number): string {
    const s = Math.max(0, Math.round(seconds));
    const [h, m, sec] = [Math.floor(s / 3600), Math.floor((s % 3600) / 60), s % 60];
    const two = (n: number) => String(n).padStart(2, "0");
    return h ? `${h}:${two(m)}:${two(sec)}` : `${m}:${two(sec)}`;
  },
};
