// Gera as imagens da página de download (docs/site): miniatura para redes sociais (og-image.png),
// ícones (apple-touch-icon, icon-192, icon-512) e favicon.ico.
//
// Uso:   node scripts/gerar-imagens-do-site.mjs
//
// Os ícones são desenhados aqui mesmo (sem dependências) com as mesmas barras de docs/site/favicon.svg.
// A miniatura é o modelo scripts/site/og.html fotografado por um Chrome, Edge ou Chromium já
// instalado. Se ele não for achado, informe o caminho em CHROME_PATH.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { deflateSync } from 'node:zlib';

const RAIZ = join(dirname(fileURLToPath(import.meta.url)), '..');
const SITE = join(RAIZ, 'docs', 'site');

// ---------- ícones ----------

const LARANJA = [0xff, 0x6a, 0x1a];
const ESCURO = [0x0e, 0x0f, 0x12];
// Barras da marca no sistema de coordenadas 24x24 de favicon.svg: [x, y, largura, altura].
const BARRAS = [
  [5, 9, 2, 6],
  [9, 6, 2, 12],
  [13, 4, 2, 16],
  [17, 8, 2, 8],
];

/** Cobertura (0 a 1) de uma barra de cantos totalmente arredondados no ponto (px, py). */
function dentroDaBarra(px, py, [x, y, w, h]) {
  const r = w / 2;
  const cx = x + r;
  const cy = Math.min(Math.max(py, y + r), y + h - r);
  return (px - cx) ** 2 + (py - cy) ** 2 <= r * r;
}

/** Ícone quadrado sem cantos arredondados (o iOS e o Android arredondam por conta própria). */
function icone(tamanho) {
  const ss = 4; // super-amostragem 4x4 para suavizar as bordas
  const pixels = Buffer.alloc(tamanho * tamanho * 3);
  const escala = 24 / tamanho;
  for (let j = 0; j < tamanho; j++) {
    for (let i = 0; i < tamanho; i++) {
      let cobertura = 0;
      for (let sj = 0; sj < ss; sj++) {
        for (let si = 0; si < ss; si++) {
          const px = (i + (si + 0.5) / ss) * escala;
          const py = (j + (sj + 0.5) / ss) * escala;
          if (BARRAS.some((b) => dentroDaBarra(px, py, b))) cobertura++;
        }
      }
      const t = cobertura / (ss * ss);
      for (let c = 0; c < 3; c++) {
        pixels[(j * tamanho + i) * 3 + c] = Math.round(LARANJA[c] * (1 - t) + ESCURO[c] * t);
      }
    }
  }
  return png(tamanho, tamanho, pixels);
}

const TABELA_CRC = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = TABELA_CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function bloco(tipo, dados) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(dados.length);
  const corpo = Buffer.concat([Buffer.from(tipo, 'latin1'), dados]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(corpo));
  return Buffer.concat([len, corpo, crc]);
}
/** PNG RGB de 8 bits. */
function png(largura, altura, rgb) {
  const linhas = Buffer.alloc((largura * 3 + 1) * altura);
  for (let j = 0; j < altura; j++) {
    rgb.copy(linhas, j * (largura * 3 + 1) + 1, j * largura * 3, (j + 1) * largura * 3);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(largura, 0);
  ihdr.writeUInt32BE(altura, 4);
  ihdr[8] = 8; // profundidade
  ihdr[9] = 2; // RGB
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    bloco('IHDR', ihdr),
    bloco('IDAT', deflateSync(linhas, { level: 9 })),
    bloco('IEND', Buffer.alloc(0)),
  ]);
}

/** favicon.ico com PNGs embutidos (aceito por todos os navegadores atuais). */
function ico(tamanhos) {
  const imagens = tamanhos.map((t) => icone(t));
  const cabecalho = Buffer.alloc(6);
  cabecalho.writeUInt16LE(1, 2); // tipo: ícone
  cabecalho.writeUInt16LE(imagens.length, 4);
  let deslocamento = 6 + 16 * imagens.length;
  const entradas = imagens.map((img, i) => {
    const e = Buffer.alloc(16);
    e[0] = tamanhos[i] % 256;
    e[1] = tamanhos[i] % 256;
    e.writeUInt16LE(1, 4); // planos
    e.writeUInt16LE(24, 6); // bits por pixel
    e.writeUInt32LE(img.length, 8);
    e.writeUInt32LE(deslocamento, 12);
    deslocamento += img.length;
    return e;
  });
  return Buffer.concat([cabecalho, ...entradas, ...imagens]);
}

// ---------- miniatura ----------

function acharNavegador() {
  const candidatos = [
    process.env.CHROME_PATH,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
    '/usr/bin/microsoft-edge',
  ];
  const achado = candidatos.find((c) => c && existsSync(c));
  if (!achado) throw new Error('Chrome, Edge ou Chromium não encontrado. Informe o caminho em CHROME_PATH.');
  return achado;
}

function miniatura(destino) {
  const tmp = mkdtempSync(join(tmpdir(), 'djpro-og-'));
  try {
    execFileSync(
      acharNavegador(),
      [
        '--headless=new',
        '--disable-gpu',
        '--hide-scrollbars',
        '--allow-file-access-from-files',
        `--user-data-dir=${tmp}`,
        '--window-size=1200,630',
        '--force-device-scale-factor=1',
        '--virtual-time-budget=4000',
        `--screenshot=${destino}`,
        pathToFileURL(join(RAIZ, 'scripts', 'site', 'og.html')).href,
      ],
      { stdio: 'ignore' },
    );
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

// ---------- execução ----------

writeFileSync(join(SITE, 'apple-touch-icon.png'), icone(180));
writeFileSync(join(SITE, 'icon-192.png'), icone(192));
writeFileSync(join(SITE, 'icon-512.png'), icone(512));
writeFileSync(join(SITE, 'favicon.ico'), ico([16, 32, 48]));
miniatura(join(SITE, 'og-image.png'));

for (const nome of ['og-image.png', 'apple-touch-icon.png', 'icon-192.png', 'icon-512.png', 'favicon.ico']) {
  console.log(`${nome}: ${(statSync(join(SITE, nome)).size / 1024).toFixed(0)} KB`);
}
