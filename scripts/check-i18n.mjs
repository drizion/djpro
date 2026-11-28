#!/usr/bin/env node
// Lint de i18n (spec §16): toda chave usada com t('...') na UI precisa existir no .ftl
// do idioma padrão, e todos os idiomas precisam ter as mesmas chaves.
// Uso: node scripts/check-i18n.mjs   (sai com código 1 se houver problema)

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const localesDir = join(root, 'locales');
const uiDir = join(root, 'app', 'ui', 'src');
const DEFAULT = 'pt-BR';

function walk(dir, exts, out = []) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, exts, out);
    else if (exts.some((e) => name.endsWith(e))) out.push(p);
  }
  return out;
}

const duplicates = [];

function keysOf(locale) {
  const keys = new Set();
  for (const f of walk(join(localesDir, locale), ['.ftl'])) {
    for (const line of readFileSync(f, 'utf8').split('\n')) {
      const m = /^([a-zA-Z][\w-]*)\s*=/.exec(line);
      if (!m) continue;
      // Chave repetida faz o Fluent falhar ao carregar o idioma (o teste do Rust também pega).
      if (keys.has(m[1])) duplicates.push(`[${locale}] chave repetida "${m[1]}" (${relative(root, f)})`);
      keys.add(m[1]);
    }
  }
  return keys;
}

const ref = keysOf(DEFAULT);
const problems = [...duplicates];

for (const locale of readdirSync(localesDir)) {
  if (locale === DEFAULT) continue;
  const k = keysOf(locale);
  for (const key of ref) if (!k.has(key)) problems.push(`[${locale}] falta a chave "${key}"`);
  for (const key of k) if (!ref.has(key)) problems.push(`[${locale}] chave a mais "${key}"`);
}

const usage = /\bt\(\s*['"]([a-zA-Z][\w-]*)['"]/g;
for (const file of walk(uiDir, ['.ts', '.svelte'])) {
  if (file.endsWith('.test.ts')) continue;
  const text = readFileSync(file, 'utf8');
  for (const m of text.matchAll(usage)) {
    if (!ref.has(m[1])) problems.push(`${relative(root, file)}: chave "${m[1]}" não existe em ${DEFAULT}`);
  }
}

if (problems.length) {
  console.error(`i18n: ${problems.length} problema(s)\n` + problems.map((p) => `  - ${p}`).join('\n'));
  process.exit(1);
}
console.log(`i18n: ok (${ref.size} chaves em ${DEFAULT})`);
