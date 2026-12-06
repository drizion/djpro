// Confere o que buscadores e redes sociais leem na página de download (docs/site): título,
// descrição, canônica, Open Graph, X (Twitter), dados estruturados, robots, sitemap, manifesto,
// ícones e a imagem de miniatura.
//
// Uso: node --test scripts/verificar-site.test.mjs

import assert from 'node:assert/strict';
import { readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const SITE_DIR = join(dirname(fileURLToPath(import.meta.url)), '..', 'docs', 'site');
const ler = (nome) => readFileSync(join(SITE_DIR, nome), 'utf8');
const html = ler('index.html');

function meta(atributo, nome) {
  return html.match(new RegExp(`<meta\\s+${atributo}="${nome}"\\s+content="([^"]*)"`, 'i'))?.[1];
}
function link(rel, extra = '') {
  return html.match(new RegExp(`<link\\s+rel="${rel}"\\s+${extra}href="([^"]*)"`, 'i'))?.[1];
}
function tamanhoPng(nome) {
  const buf = readFileSync(join(SITE_DIR, nome));
  assert.equal(buf.subarray(1, 4).toString('latin1'), 'PNG', `${nome} não é PNG`);
  return { largura: buf.readUInt32BE(16), altura: buf.readUInt32BE(20), bytes: buf.length };
}

const canonica = link('canonical');
const SITE = new URL(canonica).origin;

test('título, descrição e idioma', () => {
  assert.match(html, /<html lang="pt-BR">/);
  const titulo = html.match(/<title>([^<]+)<\/title>/)[1];
  assert.ok(titulo.length >= 20 && titulo.length <= 60, `título com ${titulo.length} caracteres`);
  const descricao = meta('name', 'description');
  assert.ok(descricao.length >= 70 && descricao.length <= 160, `descrição com ${descricao.length} caracteres`);
  assert.equal((html.match(/<h1[\s>]/g) || []).length, 1, 'precisa de um único h1');
  assert.match(html, /<meta name="viewport" content="[^"]*width=device-width/);
});

test('canônica e idioma alternativo apontam para o mesmo endereço', () => {
  assert.equal(canonica, `${SITE}/`);
  assert.equal(link('alternate', 'hreflang="pt-BR"\\s+'), canonica);
  assert.equal(link('alternate', 'hreflang="x-default"\\s+'), canonica);
  assert.match(meta('name', 'robots'), /index, follow/);
});

test('Open Graph completo (WhatsApp, Facebook, Instagram, LinkedIn, Telegram, Discord)', () => {
  for (const p of ['type', 'site_name', 'locale', 'url', 'title', 'description', 'image', 'image:alt', 'image:width', 'image:height', 'image:type']) {
    assert.ok(meta('property', `og:${p}`), `falta og:${p}`);
  }
  assert.equal(meta('property', 'og:url'), canonica);
  assert.equal(meta('property', 'og:locale'), 'pt_BR');
  assert.equal(meta('property', 'og:image'), `${SITE}/og-image.png`);
  assert.ok(meta('property', 'og:title').length <= 70);
  assert.ok(meta('property', 'og:description').length <= 200);
});

test('X (Twitter) com cartão grande', () => {
  assert.equal(meta('name', 'twitter:card'), 'summary_large_image');
  for (const p of ['title', 'description', 'image', 'image:alt']) assert.ok(meta('name', `twitter:${p}`), `falta twitter:${p}`);
  assert.equal(meta('name', 'twitter:image'), meta('property', 'og:image'));
});

test('a miniatura existe, é PNG 1200x630 e cabe nos 300 KB que o WhatsApp aceita', () => {
  const { largura, altura, bytes } = tamanhoPng('og-image.png');
  assert.deepEqual([largura, altura], [1200, 630]);
  assert.ok(bytes < 300 * 1024, `${bytes} bytes`);
  assert.equal(Number(meta('property', 'og:image:width')), largura);
  assert.equal(Number(meta('property', 'og:image:height')), altura);
});

test('ícones e manifesto', () => {
  assert.deepEqual([tamanhoPng('apple-touch-icon.png').largura, tamanhoPng('icon-192.png').largura, tamanhoPng('icon-512.png').largura], [180, 192, 512]);
  assert.ok(statSync(join(SITE_DIR, 'favicon.ico')).size > 0);
  assert.ok(statSync(join(SITE_DIR, 'favicon.svg')).size > 0);
  const manifesto = JSON.parse(ler('manifest.webmanifest'));
  assert.equal(manifesto.lang, 'pt-BR');
  for (const icone of manifesto.icons) assert.ok(statSync(join(SITE_DIR, icone.src.replace(/^\//, ''))).size > 0, icone.src);
});

test('fontes servidas pelo próprio site (nada do Google Fonts)', () => {
  assert.doesNotMatch(html, /fonts\.googleapis\.com|fonts\.gstatic\.com/);
  for (const nome of ['inter-tight-latin-var.woff2', 'jetbrains-mono-latin-var.woff2']) {
    assert.ok(statSync(join(SITE_DIR, 'fonts', nome)).size > 10_000, nome);
  }
});

test('imagens com largura e altura (evita o layout "pular" ao carregar)', () => {
  for (const tag of html.match(/<img\b[^>]*>/g)) {
    assert.match(tag, /\balt="/, `img sem alt: ${tag}`);
    if (tag.includes('media/0')) assert.match(tag, /width="\d+" height="\d+"/, `img sem tamanho: ${tag}`);
  }
});

test('dados estruturados (JSON-LD) são válidos e coerentes com a página', () => {
  const bruto = html.match(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/)[1];
  const dados = JSON.parse(bruto);
  const tipos = dados['@graph'].map((n) => n['@type']);
  assert.deepEqual(tipos, ['WebSite', 'WebPage', 'SoftwareApplication', 'FAQPage']);
  const [site, pagina, app, faq] = dados['@graph'];
  assert.equal(site.url, canonica);
  assert.equal(pagina.url, canonica);
  assert.equal(site.inLanguage, 'pt-BR');
  assert.equal(pagina.about['@id'], app['@id']);
  assert.equal(app.applicationCategory, 'MultimediaApplication');
  assert.equal(app.offers.price, '0');
  assert.ok(app.image.startsWith(SITE));
  for (const url of app.screenshot) assert.ok(url.startsWith(SITE), url);

  // As perguntas do JSON-LD precisam existir, com o mesmo texto, na própria página.
  const visiveis = [...html.matchAll(/<summary>([^<]+)<\/summary>/g)].map((m) => m[1]);
  const estruturadas = faq.mainEntity.map((q) => q.name);
  assert.deepEqual(estruturadas, visiveis);
});

test('robots.txt e sitemap.xml', () => {
  const robots = ler('robots.txt');
  assert.match(robots, /User-agent: \*/);
  assert.match(robots, /Allow: \//);
  assert.match(robots, new RegExp(`Sitemap: ${SITE}/sitemap\\.xml`));
  const sitemap = ler('sitemap.xml');
  assert.match(sitemap, new RegExp(`<loc>${SITE}/</loc>`));
  assert.match(sitemap, /<lastmod>\d{4}-\d{2}-\d{2}<\/lastmod>/);
});

test('a página 404 não é indexada', () => {
  assert.match(ler('404.html'), /<meta name="robots" content="noindex">/);
});
