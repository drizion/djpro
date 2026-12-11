/**
 * Backend simulado para desenvolver e revisar a UI no navegador, sem o Tauri.
 * Ativo só em desenvolvimento, com `?mock` na URL (ver main.ts). Nunca entra no build.
 * Os dados imitam o protótipo (Sets 2026, 2.847 faixas).
 */
import { emit } from '@tauri-apps/api/event';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import type { Edit, ExportConfig, ExportProfilePatch, FolderPreview, LibraryStats, TrackQuery, WorkspaceDto } from '../ipc';
import { mockLibrary } from './mockLibrary';

const stats: LibraryStats = {
  total: 2847,
  total_bytes: 23.8 * 1024 ** 3,
  by_format: [
    ['mp3', 1390],
    ['wav', 1204],
    ['flac', 188],
    ['aiff', 65],
  ],
  missing_artist: 37,
  missing_title: 4,
  missing_genre: 912,
  genre_unconfirmed: 0,
  missing_bpm: 2100,
  low_bitrate: 41,
  corrupt: 3,
  missing_files: 0,
  possible_duplicates: 14,
};

if (globalThis.__DJPRO_DEMO__) Object.assign(stats, mockLibrary.demoStats());

let ws: WorkspaceDto | null = null;
let telemetry: 'unset' | 'on' | 'off' = 'unset';
let usage: 'unset' | 'on' | 'off' = 'unset';

// Pendrive DJPro simulado: estado em memória (`/?mock`). A chave é fictícia.
// `?pendrive` já liga o recurso experimental (útil para capturas de tela).
let mockPickCount = 0;
const mockExperimental: Record<string, boolean> = { pendrive: new URLSearchParams(location.search).has('pendrive') };
let mockKey: string | null = null;
const MOCK_KEY_TEXT = 'DJPRO-KEY-1:7f3a91c2e08b4d5a9c61f2b7a3d84e105f6c9b2a1d7e03c48b5f9a6d2e1c7b30:7f3a91c2';
const mockKnown: import('../ipc').KnownPendrive[] = [
  { id: 'a1', label: 'DJPRO-SET', prepared: '2026-12-06', tracks: 1020, last_applied: '2026-12-07', verified: true },
  { id: 'a2', label: 'CLUB-A', prepared: '2026-11-18', tracks: 640, last_applied: '2026-12-01', verified: false },
  { id: 'a3', label: 'RESERVA', prepared: '2026-10-02', tracks: null, last_applied: null, verified: false },
];
// "Ontem 22:10" na hora local de quem abre o mock.
const yesterday2210 = ((): string => {
  const d = new Date();
  d.setDate(d.getDate() - 1);
  d.setHours(22, 10, 0, 0);
  return d.toISOString().replace(/\.\d{3}Z$/, 'Z');
})();
const noApply = { tracks: null, last_applied: null };
const mockDrives: import('../ipc').Drive[] = [
  { mount: 'E:/', label: 'DJPRO-SET', filesystem: 'exFAT', total: 59.6e9, free: 21.4e9, status: 'djpro', reason: null, created: '2026-12-06', tracks: 1020, last_applied: yesterday2210 },
  { mount: 'F:/', label: 'NOVO', filesystem: 'exFAT', total: 28.8e9, free: 28.8e9, status: 'new', reason: null, created: null, ...noApply },
  { mount: 'G:/', label: 'XDJ-BACKUP', filesystem: 'exFAT', total: 119e9, free: 40e9, status: 'refused', reason: 'pendrive-rekordbox-traces', created: null, ...noApply },
  { mount: 'H:/', label: 'CARTÃO', filesystem: 'NTFS', total: 64e9, free: 30e9, status: 'refused', reason: 'pendrive-filesystem', created: null, ...noApply },
];
const params = new URLSearchParams(location.search);
if (params.has('missing')) mockLibrary.seedMissing(Number(params.get('missing')) || 3);

function workspace(name: string, file: string): WorkspaceDto {
  return {
    file,
    config: {
      workspace: {
        format_version: 1,
        id: 'mock',
        name,
        created_at: new Date().toISOString(),
        locale: 'pt-BR',
        theme: 'estudio-escuro',
      },
      sources: [],
      conversion: { preset: 'xdj-mp3-320', apply_to: ['wav'], keep_original: true },
      genres: { favorites: [] },
      modules: {},
    },
  };
}

async function fakeScan(): Promise<void> {
  const total = stats.total;
  for (let found = 250; found < total; found += 250) {
    await emit('scan://progress', { done: found, total: null, stage_key: 'scan-stage-discover' });
    await new Promise((r) => setTimeout(r, 60));
  }
  for (let done = 0; done <= total; done += 256) {
    await emit('scan://progress', { done, total, stage_key: 'scan-stage-read' });
    await new Promise((r) => setTimeout(r, 90));
  }
  await emit('scan://done', {
    report: {
      found: total,
      new_or_changed: total,
      unchanged: 0,
      missing: 0,
      relocated: 2,
      unreadable: 3,
      unreachable_sources: [],
      canceled: false,
      elapsed_ms: 1800,
    },
    stats,
  });
}

let sigDone = 1200;
const SIG_TOTAL = 2847;
let sigRunning = false;

async function fakeSignature(): Promise<void> {
  sigRunning = true;
  while (sigDone < SIG_TOTAL) {
    sigDone = Math.min(SIG_TOTAL, sigDone + 150);
    await emit('signature://progress', { done: sigDone, total: SIG_TOTAL, stage_key: 'job-signature' });
    await new Promise((r) => setTimeout(r, 120));
  }
  sigRunning = false;
  mockLibrary.markTimbreReady();
  await emit('signature://done', { computed: SIG_TOTAL - 1200, failed: 0, canceled: false });
}

/** Resolução em massa simulada: confere, depois manda para a lixeira, com andamento. */
async function fakeDuplicatesApply(): Promise<void> {
  const total = 12;
  await emit('duplicates://progress', { done: 0, total: 0, stage_key: 'dup-bulk-search' });
  await new Promise((r) => setTimeout(r, 500));
  for (let done = 4; done <= total; done += 4) {
    await emit('duplicates://progress', { done, total, stage_key: 'dup-bulk-verify' });
    await new Promise((r) => setTimeout(r, 500));
  }
  await emit('duplicates://progress', { done: 1, total: 2, stage_key: 'dup-bulk-apply' });
  await new Promise((r) => setTimeout(r, 500));
  await emit('duplicates://done', mockLibrary.dupApplyAuto());
}

/** Conversão para MP3 320 simulada (grupo a grupo). */
async function fakeDuplicatesConvert(keys: string[]): Promise<void> {
  await emit('duplicates://progress', { done: 0, total: 0, stage_key: 'dup-bulk-search' });
  await new Promise((r) => setTimeout(r, 500));
  for (let done = 1; done <= keys.length; done++) {
    await emit('duplicates://progress', { done, total: keys.length, stage_key: 'dup-convert-apply' });
    await new Promise((r) => setTimeout(r, 700));
  }
  await emit('duplicates://done', mockLibrary.dupConvert(keys));
}

let mockTrash = [
  { stamp: '2026-12-07T21-45-00', path: 'Contents/Rampa/Tangerine.mp3', size: 8.6e6 },
  { stamp: '2026-12-07T21-45-00', path: 'Contents/Fisher/Atmosphere.mp3', size: 10.2e6 },
  { stamp: '2026-12-05T19-32-00', path: 'Contents/Mau P/Gimme That Bass.mp3', size: 9.1e6 },
];

const mockBackups = [
  { stamp: '2026-12-07T21-45-00', bytes: 412e6, items: 360, excess: false },
  { stamp: '2026-12-06T22-10-00', bytes: 340e6, items: 298, excess: false },
  { stamp: '2026-12-05T19-32-00', bytes: 128e6, items: 84, excess: false },
  { stamp: '2026-11-28T18-40-00', bytes: 87e6, items: 40, excess: true },
];

async function fakePendrivePlan(): Promise<void> {
  for (let done = 0; done <= 1020; done += 170) {
    await emit('pendrive://progress', { done, total: 1020, stage_key: 'job-pendrive-plan' });
    await new Promise((r) => setTimeout(r, 120));
  }
  await emit('pendrive://plan', {
    mount: 'E:/',
    added: 312,
    replaced: 48,
    trash: 7,
    conflicts: 1,
    unchanged: 953,
    skipped: 2,
    reused: 900,
    inPlace: 640,
    bytes: 2.1e9,
    free: 21.4e9,
    fits: true,
    backups: mockBackups.length,
    external_changes: true,
    more: 361,
    rows: [
      { kind: 'conflict', path: 'Contents/Mau P/Drugs From Amsterdam (2).mp3', size: 14.2e6, wanted: 'Contents/Mau P/Drugs From Amsterdam.mp3' },
      { kind: 'new', path: 'Contents/Fisher/Losing It.mp3', size: 9.8e6, wanted: null },
      { kind: 'new', path: 'Contents/Dom Dolla/Pump The Brakes.mp3', size: 11.4e6, wanted: null },
      { kind: 'new', path: 'Contents/John Summit/Where You Are.mp3', size: 12.1e6, wanted: null },
      { kind: 'updated', path: 'PIONEER/USBANLZ/P01A/00001A2B/ANLZ0000.DAT', size: 14e3, wanted: null },
      { kind: 'updated', path: 'PIONEER/rekordbox/export.pdb', size: 3.2e6, wanted: null },
      { kind: 'trash', path: 'Contents/Rampa/Tangerine.mp3', size: 0, wanted: null },
    ],
  });
}

async function fakePendriveApply(): Promise<void> {
  const wait = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));
  const step = (phase: string, done: number, total: number, bytes_done: number, bytes_total: number) =>
    emit('pendrive://apply-progress', { phase, done, total, bytes_done, bytes_total });
  await step('backup', 0, 48, 0, 412e6);
  await wait(300);
  await step('backup', 48, 48, 412e6, 412e6);
  await step('trash', 7, 7, 0, 0);
  for (let n = 0; n <= 312; n += 52) {
    await step('audio', n, 312, (n / 312) * 2.1e9, 2.1e9);
    await wait(260);
  }
  await step('analysis', 360, 360, 5e6, 5e6);
  await step('library', 2, 2, 3.2e6, 3.2e6);
  await step('flush', 0, 41, 0, 0);
  await wait(500);
  await step('flush', 41, 41, 0, 0);
  await step('verify', 674, 674, 2.1e9, 2.1e9);
  await emit('pendrive://applied', { added: 312, replaced: 48, trashed: 7, bytes: 2.1e9, stamp: '2026-12-07T21-48-12', seconds: 192 });
}

async function fakeConvert(): Promise<void> {
  const total = 312;
  for (let done = 0; done < total; done += 24) {
    await emit('convert://progress', { done, total, stage_key: 'job-convert' });
    await new Promise((r) => setTimeout(r, 90));
  }
  await emit('convert://done', {
    converted: total - 2,
    failed: [{ id: 5, code: 'exists' }, { id: 9, code: 'decode' }],
    canceled: false,
    bytes_in: (total - 2) * 52_000_000,
    bytes_out: (total - 2) * 18_000_000,
    can_undo: true,
  });
}

async function fakeBpm(options: { ids: number[] | null; exclude_bpm?: number[] }): Promise<void> {
  const total = options.ids?.length ?? 120;
  const step = Math.max(1, Math.ceil(total / 10));
  for (let done = 0; done <= total; done += step) {
    await emit('bpm://progress', { done, total, stage_key: 'job-bpm' });
    await new Promise((r) => setTimeout(r, 90));
  }
  mockLibrary.runBpm(options.ids, options.exclude_bpm ?? []);
  await emit('bpm://done', { analyzed: total, failed: 0, canceled: false });
}

async function fakeKey(options: { ids: number[] | null }): Promise<void> {
  const total = options.ids?.length ?? 120;
  for (let done = 0; done <= total; done += Math.max(1, Math.round(total / 10))) {
    await emit('key://progress', { done, total, stage_key: 'job-key' });
    await new Promise((r) => setTimeout(r, 90));
  }
  mockLibrary.runKey(options.ids);
  await emit('key://done', { analyzed: total, failed: 0, canceled: false });
}

async function fakeEnergy(options: { ids: number[] | null }): Promise<void> {
  const total = options.ids?.length ?? 120;
  for (let done = 0; done <= total; done += Math.max(1, Math.round(total / 10))) {
    await emit('energy://progress', { done, total, stage_key: 'job-energy' });
    await new Promise((r) => setTimeout(r, 90));
  }
  const action = mockLibrary.runEnergy(options.ids);
  await emit('energy://done', { analyzed: total, failed: 0, canceled: false, action });
}

let tagsCanceled = false;

/** Gravação simulada: emite o andamento arquivo a arquivo, como o backend de verdade. */
async function fakeWriteTags(ids?: number[]): Promise<unknown> {
  tagsCanceled = false;
  const total = ids?.length ?? 120;
  let done = 0;
  for (; done < total && !tagsCanceled; done++) {
    await emit('tags://progress', { done: done + 1, total, failed: done > 90 ? 1 : 0, file: `Faixa ${done + 1} - Artista.mp3` });
    await new Promise((r) => setTimeout(r, 40));
  }
  const report = mockLibrary.writeTags(ids) as Record<string, unknown>;
  return { ...report, canceled: tagsCanceled, total };
}

async function fakeExport(config: ExportConfig, destination: string): Promise<void> {
  const { copied, unchanged } = mockLibrary.recordExport(config, destination);
  const total = copied + unchanged;
  for (let done = 0; done < total; done += 40) {
    await emit('export://progress', { done, total, stage_key: 'job-export' });
    await new Promise((r) => setTimeout(r, 80));
  }
  await emit('export://done', {
    copied,
    unchanged,
    replaced: 0,
    failed: [],
    canceled: false,
    bytes: copied * 9_000_000,
    can_undo: copied > 0,
  });
}

const MOCK_ARTWORK_DIR = '/mock-artwork';

/** Capa simulada: um quadrado com gradiente e o número da imagem, como SVG. */
function mockCover(path: string): string {
  const hash = path.split('/').pop()?.replace('.thumb.jpg', '') ?? '';
  const n = Number(/\d+/.exec(hash)?.[0] ?? 0);
  const hue = (n * 47) % 360;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} 70% 55%)"/><stop offset="1" stop-color="hsl(${(hue + 60) % 360} 60% 25%)"/></linearGradient></defs><rect width="64" height="64" fill="url(#g)"/><circle cx="32" cy="32" r="14" fill="none" stroke="rgba(255,255,255,.55)" stroke-width="3"/><text x="6" y="58" font-family="sans-serif" font-size="9" fill="rgba(255,255,255,.8)">${hash}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/** Pastas da área simulada: uma delas "não existe neste computador" (tela Reconectar pastas). */
const mockSources = [
  { id: 1, root: 'D:/Musicas', reachable: true, tracks: 2435, missing: 3 },
  { id: 2, root: 'E:/Pendrive/Musicas', reachable: false, tracks: 412, missing: 0 },
];

/** Consolidar projeto simulado: três dispositivos, nomes repetidos e uma faixa ausente. */
function mockConsolidatePreview(destination: string, layout: string): Record<string, unknown> {
  const sources = [
    { id: 1, root: 'D:/Musicas', tracks: 2435, bytes: 21_300_000_000, missing: 1, reachable: true, disk: 'slow' },
    { id: 2, root: 'C:/Users/dj/Downloads/Packs', tracks: 318, bytes: 2_900_000_000, missing: 0, reachable: true, disk: 'ssd' },
    { id: 3, root: 'E:/Pendrive/Musicas', tracks: 412, bytes: 3_700_000_000, missing: 0, reachable: true, disk: 'slow' },
  ];
  const flat = layout === 'flat';
  const to = (folder: string, rel: string): string => (flat ? rel.split('/').pop()! : `${folder}/${rel}`);
  return {
    sources,
    copy: destination ? 3164 : 0,
    already: 0,
    reuse: 0,
    renamed: flat ? 14 : 0,
    bytes: 27_900_000_000,
    free: 238_000_000_000,
    enough_space: true,
    dest_disk: 'ssd',
    parallel: false,
    missing: [{ id: 77, title: 'Losing It (Original Mix)', from: 'D:/Musicas/Tech House/Fisher - Losing It.mp3' }],
    samples: [
      { title: 'Losing It', from: 'D:/Musicas/House/Fisher - Losing It.mp3', to: to('Musicas', 'House/Fisher - Losing It.mp3'), renamed: false },
      { title: 'Cola Intro', from: 'C:/Users/dj/Downloads/Packs/Intro.wav', to: flat ? 'Intro (2).wav' : 'Packs/Intro.wav', renamed: flat },
      { title: 'Intro', from: 'E:/Pendrive/Musicas/Intro.wav', to: to('Musicas (2)', 'Intro.wav'), renamed: false },
      { title: 'Rhythm Is a Dancer', from: 'D:/Musicas/Classicos/Snap - Rhythm Is a Dancer.mp3', to: to('Musicas', 'Classicos/Snap - Rhythm Is a Dancer.mp3'), renamed: false },
    ],
    blocked: destination ? null : 'empty',
  };
}

const MOCK_PACK_HEADER = (variant: 'analyses' | 'full') => ({
  format: 'djpro-package',
  version: 1,
  created_at: 1_765_000_000,
  app_version: '0.1.9',
  variant,
  workspace_name: 'Meu set',
  tracks: 3164,
  without_signature: 12,
  playlists: 9,
  sources: [
    { name: 'Musicas', tracks: 2100 },
    { name: 'Pendrive', tracks: 1064 },
  ],
  audio: variant === 'full' ? [{ entry: 0, source: 'Musicas', rel_path: 'House/a.mp3', size: 9_800_000 }] : [],
  audio_failed: [],
});

async function fakePackage(kind: 'export' | 'import', full: boolean): Promise<void> {
  const total = 3164;
  for (let done = 0; done < total; done += 400) {
    await emit('package://progress', { done, total, stage_key: kind === 'export' ? 'package-stage-audio' : 'package-stage-extract' });
    await new Promise((r) => setTimeout(r, 120));
  }
  await emit(
    'package://done',
    kind === 'export'
      ? { kind: 'exported', header: MOCK_PACK_HEADER(full ? 'full' : 'analyses') }
      : {
          kind: 'imported',
          written: full ? 3164 : 0,
          reused: 0,
          renamed: full ? 2 : 0,
          applied: {
            changes: { tracks_changed: 3100, fields: 8800, cues: 5230, beatgrids: 2400, suggestions: 130 },
            playlists: { created: 9, reused: 0, tracks_added: 412, tracks_missing: full ? 0 : 38, skipped: 0 },
            unmatched: full ? 0 : 38,
          },
          signature_missing: full ? 0 : 38,
        },
  );
}

async function fakeConsolidate(): Promise<void> {
  const total = 3164;
  for (let done = 0; done < total; done += 300) {
    await emit('consolidate://progress', { done, total, stage_key: 'job-consolidate' });
    await new Promise((r) => setTimeout(r, 120));
  }
  await emit('consolidate://done', {
    moved: total,
    copied: total,
    already: 0,
    reused: 0,
    failed: [],
    missing: [{ id: 77, title: 'Losing It (Original Mix)', from: 'D:/Musicas/Tech House/Fisher - Losing It.mp3' }],
    released: ['C:/Users/dj/Downloads/Packs', 'E:/Pendrive/Musicas'],
    canceled: false,
    bytes: 27_900_000_000,
    can_undo: true,
    workspace: null,
  });
}

/**
 * Demonstração da fila de processos (`/?mock&fila`): alguns trabalhos ficam "rodando" para dar
 * para ver a aba, e o botão Cancelar de cada um encerra o trabalho de mentira.
 */
const demoCancel = new Map<string, () => void>();

async function fakeQueueDemo(): Promise<void> {
  const wait = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));
  const slow = async (
    event: string,
    cancelCmd: string,
    total: number | null,
    stage: string,
    startAt: number,
    done: () => Promise<void>,
    canceled: () => Promise<void>,
  ): Promise<void> => {
    let stop = false;
    demoCancel.set(cancelCmd, () => (stop = true));
    for (let n = startAt; total === null || n < total; n += Math.max(1, Math.round((total ?? 400) / 60))) {
      await emit(`${event}://progress`, { done: n, total, stage_key: stage });
      await wait(500);
      if (stop) return canceled();
    }
    await done();
  };
  // Já terminados: um com sucesso, um com falhas e um cancelado.
  await emit('key://progress', { done: 120, total: 120, stage_key: 'job-key' });
  await emit('key://done', { analyzed: 120, failed: 0, canceled: false, action: null });
  await emit('convert://progress', { done: 100, total: 312, stage_key: 'job-convert' });
  await emit('convert://done', { converted: 308, failed: [{ id: 5, code: 'exists' }, { id: 9, code: 'decode' }, { id: 11, code: 'decode' }, { id: 14, code: 'io' }], canceled: false, bytes_in: 1, bytes_out: 1, can_undo: true });
  await emit('signature://progress', { done: 40, total: 2847, stage_key: 'job-signature' });
  await emit('signature://done', { computed: 1180, failed: 0, canceled: true });
  await emit('energy://progress', { done: 3, total: 120, stage_key: 'job-energy' });
  await emit('energy://failed', { code: 'io', detail: 'demo' });
  // Em andamento (ficam assim até cancelar, para dar tempo de olhar).
  void slow('bpm', 'bpm_cancel', 2847, 'job-bpm', 1180, async () => emit('bpm://done', { analyzed: 2847, failed: 0, canceled: false }), async () => emit('bpm://done', { analyzed: 1300, failed: 0, canceled: true }));
  void slow('export', 'export_cancel', 1020, 'job-export', 340, async () => emit('export://done', { copied: 1020, unchanged: 0, replaced: 0, failed: [], canceled: false, bytes: 1, can_undo: true }), async () => emit('export://done', { copied: 400, unchanged: 0, replaced: 0, failed: [], canceled: true, bytes: 1, can_undo: true }));
  void slow('scan', 'scan_cancel', null, 'scan-stage-read', 1500, async () => undefined, async () => undefined);
  await emit('pendrive://apply-progress', { phase: 'audio', done: 96, total: 312, bytes_done: 6e8, bytes_total: 2.1e9 });
  demoCancel.set('pendrive_cancel', () => void emit('pendrive://canceled', {}));
}

export function installMockBackend(): void {
  mockWindows('main');
  if (params.has('fila')) setTimeout(() => void fakeQueueDemo(), 1500);
  mockIPC(
    async (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      const demo = demoCancel.get(cmd);
      if (demo) {
        demo();
        demoCancel.delete(cmd);
        return null;
      }
      switch (cmd) {
        case 'plugin:dialog|save':
          return 'D:/DJ/Sets 2026.djpro';
        case 'plugin:dialog|open':
          // Cada escolha de pasta devolve a próxima: o disco do PC e depois um HD em USB.
          return (a.options as { directory?: boolean } | undefined)?.directory
            ? ['D:/Musicas', 'I:/Sets HD', 'I:/Promos'][mockPickCount++ % 3]
            : 'D:/DJ/Sets 2026.djpro';
        case 'workspace_create':
        case 'workspace_open':
          ws = workspace('Sets 2026', String(a.file));
          if (cmd === 'workspace_open') ws.config.sources.push({
            path: 'Musicas',
            absolute_hint: 'D:/Musicas',
            recursive: true,
            include: ['wav', 'mp3', 'flac', 'aiff'],
            exclude_globs: [],
          });
          return ws;
        case 'workspace_current':
          return ws;
        case 'workspace_add_source': {
          if (!ws) throw { code: 'no-workspace', detail: '' };
          const path = String(a.path);
          mockLibrary.setExcluded(false);
          ws.config.sources.push({
            path,
            absolute_hint: path,
            recursive: true,
            include: ['wav', 'aiff', 'flac', 'mp3', 'm4a', 'ogg'],
            exclude_globs: [],
          });
          return structuredClone(ws);
        }
        case 'workspace_remove_source_by_root':
          ws!.config.sources = ws!.config.sources.filter((x) => (x.absolute_hint ?? x.path) !== String(a.root));
          mockLibrary.setExcluded(true);
          return structuredClone(ws);
        case 'workspace_remove_source':
          ws?.config.sources.splice(Number(a.index), 1);
          mockLibrary.setExcluded(true);
          return structuredClone(ws);
        case 'folder_preview':
          return { audio_files: 2900, bytes: 23.8 * 1024 ** 3 } satisfies FolderPreview;
        case 'scan_start':
          void fakeScan();
          return null;
        case 'scan_cancel':
          return null;
        case 'library_stats':
          return { ...stats, genre_unconfirmed: mockLibrary.genreUnconfirmedCount(), missing_files: mockLibrary.missingCount() };
        case 'app_info':
          return { version: 'dev', locale: 'pt-BR' };
        case 'update_check':
          // `?mock&update` simula uma versão nova; `&update=manual` simula instalação por pacote.
          if (!params.has('update')) return null;
          return {
            version: '0.2.0',
            current: 'dev',
            notes: null,
            can_install: params.get('update') !== 'manual',
          };
        case 'update_install':
          void (async () => {
            for (let done = 0; done <= 100; done += 10) {
              await emit('update://progress', { downloaded: done * 1_000_000, total: 100_000_000 });
              await new Promise((r) => setTimeout(r, 150));
            }
          })();
          await new Promise((r) => setTimeout(r, 1700));
          return null;
        case 'track_reveal':
        case 'folder_reveal':
        case 'update_restart':
        case 'update_open_releases':
        case 'telemetry_report_frontend':
          return null;
        case 'telemetry_state':
          return { available: true, consent: telemetry };
        case 'telemetry_set':
          telemetry = a.enabled ? 'on' : 'off';
          return null;
        case 'usage_state':
          return { available: true, consent: usage };
        case 'usage_set':
          usage = a.enabled ? 'on' : 'off';
          return null;
        case 'experimental_state':
          return ['pendrive', 'device_library', 'master_db'].map((id) => ({
            id,
            available: id === 'pendrive' || id === 'device_library',
            enabled: !!mockExperimental[id],
          }));
        case 'experimental_set':
          mockExperimental[String(a.id)] = !!a.enabled;
          return null;
        case 'pendrive_key_status':
          return {
            fingerprint: mockKey ? '7F3A-91C2' : null,
            created: mockKey ? '2026-12-06' : null,
            pendrives: mockKey ? mockKnown.length : 0,
          };
        case 'pendrive_known_list':
          return mockKey ? mockKnown : [];
        case 'pendrive_key_save_file':
          return null;
        case 'pendrive_key_read_file':
          return MOCK_KEY_TEXT;
        case 'pendrive_key_export':
          mockKey = MOCK_KEY_TEXT;
          return MOCK_KEY_TEXT;
        case 'pendrive_key_import_preview': {
          if (!String(a.text).startsWith('DJPRO-KEY-1:')) throw { code: 'pendrive-key-format', detail: '' };
          return { current: mockKey ? '7F3A-91C2' : null, incoming: 'B01D-44E7', replaces: !!mockKey };
        }
        case 'pendrive_key_import':
          mockKey = String(a.text);
          return { fingerprint: 'B01D-44E7', created: '2026-12-06', pendrives: 0 };
        case 'device_import_list':
          return [{ mount: 'G:/', label: 'XDJ-BACKUP', filesystem: 'exFAT', total: 119e9, pdb: true, one_library: true }];
        case 'device_import_preview':
        case 'device_import_apply':
          return {
            tracks: 1627,
            existing: 1480,
            new: 142,
            new_bytes: 1.4e9,
            copied: cmd === 'device_import_apply' && a.copyNew ? 142 : 0,
            no_audio: 5,
            with_grid: 1620,
            with_warnings: 3,
            tracks_changed: a.overwrite ? 412 : 233,
            fields_changed: a.overwrite ? 905 : 388,
            cues_new: 3105,
            grids_new: 211,
            playlists: 24,
            playlists_new: 25,
            new_samples: ['Kerri Chandler — Rain', 'Moodymann — Shades of Jae', 'Floating Points — Silhouettes'],
          };
        case 'pendrive_list':
          return mockDrives;
        case 'pendrive_prepare': {
          const d = mockDrives.find((x) => x.mount === a.mount);
          if (!d) throw { code: 'not-found', detail: '' };
          mockKey ??= MOCK_KEY_TEXT;
          d.status = 'djpro';
          d.created = '2026-12-06';
          return d;
        }
        case 'pendrive_plan_start':
          void fakePendrivePlan();
          return null;
        case 'pendrive_apply_start':
          void fakePendriveApply();
          return null;
        case 'pendrive_eject': {
          await new Promise((r) => setTimeout(r, 1200));
          // `?eject=failed` e `?eject=unsupported` mostram os outros resultados.
          const mode = new URLSearchParams(location.search).get('eject');
          if (mode === 'failed') return { status: 'failed', detail: 'target is busy' };
          if (mode === 'unsupported') return { status: 'unsupported', detail: '' };
          return { status: 'ejected', detail: '' };
        }
        case 'pendrive_cancel':
          return null;
        case 'pendrive_backups':
          return mockBackups;
        case 'pendrive_restore':
        case 'pendrive_backup_delete':
          return null;
        case 'pendrive_trash_list':
          return mockTrash;
        case 'pendrive_trash_restore':
          mockTrash = mockTrash.filter((i) => !(i.stamp === a.stamp && i.path === a.path));
          return null;
        case 'library_query':
          return mockLibrary.query(a.query as TrackQuery);
        case 'bpm_common':
          return mockLibrary.commonBpms(Number(a.limit ?? 8));
        case 'artists_list':
          return mockLibrary.artists(String(a.search ?? ''), Number(a.limit ?? 40));
        case 'folders_list':
          return mockLibrary.folders();
        case 'genres_list':
          return mockLibrary.genres();
        case 'tracks_update':
          return mockLibrary.update(a.ids as number[], a.edits as Edit[]);
        case 'history_undo':
          return mockLibrary.undo();
        case 'history_redo':
          return mockLibrary.redo();
        case 'history_state':
          return mockLibrary.state();
        case 'filename_preview':
          return mockLibrary.filenamePreview(a.ids as number[], a.pattern as string | null);
        case 'filename_apply':
          return mockLibrary.filenameApply(
            a.ids as number[],
            a.pattern as string | null,
            a.fields as string[],
            a.overwrite as boolean,
          );
        case 'genre_create':
          return mockLibrary.genreOp('create', a);
        case 'genre_rename':
          return mockLibrary.genreOp('rename', a);
        case 'genre_set_color':
          return mockLibrary.genreOp('set_color', a);
        case 'genre_set_favorite':
          return mockLibrary.genreOp('set_favorite', a);
        case 'genre_group':
          return mockLibrary.genreGroup(a);
        case 'genre_set_parent':
          return mockLibrary.genreOp('set_parent', a);
        case 'genre_merge':
          return mockLibrary.genreOp('merge', a);
        case 'genre_delete':
          return mockLibrary.genreOp('delete', a);
        case 'genre_delete_empty':
          return mockLibrary.genreDeleteEmpty();
        case 'track_audio_path':
          return '';
        case 'duplicates_list':
          // A busca real demora: o atraso deixa ver o resultado guardado enquanto confere.
          return new Promise((r) => setTimeout(() => r(mockLibrary.duplicates()), 1500));
        case 'consolidate_preview':
          return mockConsolidatePreview(String(a.destination), String(a.layout));
        case 'consolidate_start':
          void fakeConsolidate();
          return null;
        case 'consolidate_cancel':
          return null;
        case 'package_estimate':
          return { tracks: 3164, audio_bytes: 31_000_000_000, without_signature: 12 };
        case 'package_inspect':
          return MOCK_PACK_HEADER(String(a.path).includes('leve') ? 'analyses' : 'full');
        case 'package_export_start':
          void fakePackage('export', Boolean(a.includeAudio));
          return null;
        case 'package_import_start':
          void fakePackage('import', !String(a.path).includes('leve'));
          return null;
        case 'package_cancel':
          return null;
        case 'relocate_sources':
          return mockSources.map((x) => ({ ...x }));
        case 'relocate_remap_preview':
          return { found: 405, missing: 5, mismatched: 2 };
        case 'relocate_remap_apply': {
          const src = mockSources.find((x) => x.id === Number(a.source));
          if (src) Object.assign(src, { root: String(a.newRoot), reachable: true, missing: 5 });
          return { action: null, rows: [], can_undo: true, can_redo: false };
        }
        case 'relocate_search': {
          const rows = mockLibrary.query({ view: 'all', genre: null, folder: null, search: '', sort: 'artist', descending: false, offset: 0, limit: 4 }).rows;
          return rows.map((row, i) => ({
            row,
            path: `${i === 3 ? 'F:/Backup' : 'D:/Musicas/Movidas'}/${row.rel_path.split('/').pop()}`,
            level: i === 2 ? 'name-size' : i === 1 ? 'audio-hash' : 'quick-hash',
            confidence: i === 2 ? 0.6 : 0.95,
            ambiguous: i === 2,
            exact: i < 2,
            inside: i !== 3,
          }));
        }
        case 'missing_dismiss':
          return mockLibrary.dismissMissing(a.ids as number[], Boolean(a.dismissed));
        case 'relocate_cancel':
          return null;
        case 'project_devices': {
          // Simulado: pastas em F:/I: (ou /media) são de pendrive/HD USB.
          const removable = (f: string): boolean => /^[F-Z]:/i.test(f) || f.startsWith('/media');
          const groups = new Map<string, string[]>();
          for (const f of a.folders as string[]) {
            const key = removable(f) ? f.slice(0, 3) : 'C:/';
            groups.set(key, [...(groups.get(key) ?? []), f]);
          }
          return [...groups.entries()]
            .map(([mount, folders]) => ({ mount, label: mount === 'C:/' ? 'Windows' : 'HD Toshiba', removable: mount !== 'C:/', folders }))
            .sort((x, y) => Number(y.removable) - Number(x.removable));
        }
        case 'relocate_apply': {
          const m = a.matches as [number, string][];
          const src = mockSources[0];
          if (src) src.missing = Math.max(0, src.missing - m.length);
          return { action: { id: 1, description_key: 'history-relink', args_json: null, tracks: m.map(([id]) => id) }, rows: [], can_undo: true, can_redo: false, skipped: [] };
        }
        case 'similar_tracks':
          return mockLibrary.similar(a.ids as number[], Number(a.limit ?? 10));
        case 'duplicates_align':
          return (a.ids as number[]).map((id, i) => ({ id, offset_ms: i === 0 ? 0 : 46 * i, aligned: i < 2 }));
        case 'duplicates_ignore':
        case 'duplicates_unignore':
          return mockLibrary.dupIgnore(String(a.key), cmd === 'duplicates_ignore');
        case 'duplicates_apply_auto':
          void fakeDuplicatesApply();
          return null;
        case 'duplicates_convert_start':
          void fakeDuplicatesConvert((a.items as { key: string }[]).map((i) => i.key));
          return null;
        case 'duplicates_apply_cancel':
          return null;
        case 'review_clear':
          return mockLibrary.reviewClear();
        case 'duplicates_resolve':
          return mockLibrary.dupResolve(String(a.key));
        case 'manifest_export':
          return { exported: 2790, without_signature: 57 };
        case 'manifest_preview':
          return {
            entries: 2790,
            by_audio: 2610,
            by_file: 12,
            by_fingerprint: 94,
            unmatched: 74,
            changes: { tracks_changed: a.overwrite ? 2540 : 2210, fields: a.overwrite ? 9120 : 6480, cues: 5230, beatgrids: 2400, suggestions: 130 },
            signature_missing: 38,
          };
        case 'manifest_import':
          return { changes: { tracks_changed: 2210, fields: 6480, cues: 5230, beatgrids: 2400, suggestions: 130 }, can_undo: true, can_redo: false };
        case 'signature_status':
          return { done: sigDone, total: SIG_TOTAL, running: sigRunning };
        case 'signature_start':
          void fakeSignature();
          return null;
        case 'signature_cancel':
          return null;
        case 'convert_preview': {
          const o = a.options as { formats: string[] };
          const n = o.formats.includes('wav') ? 312 : 0;
          return { tracks: n, bytes: n * 52_000_000, estimated_bytes: n * 18_000_000, already: 4 };
        }
        case 'convert_start':
          void fakeConvert();
          return null;
        case 'convert_cancel':
          return null;
        case 'bpm_start':
          void fakeBpm(a.options as { ids: number[] | null; exclude_bpm?: number[] });
          return null;
        case 'bpm_cancel':
          return null;
        case 'key_start':
          void fakeKey(a.options as { ids: number[] | null });
          return null;
        case 'key_cancel':
          return null;
        case 'energy_start':
          void fakeEnergy(a.options as { ids: number[] | null });
          return null;
        case 'energy_cancel':
          return null;
        case 'playlist_list':
          return mockLibrary.playlistList();
        case 'playlist_tracks':
          return mockLibrary.playlistTracks(Number(a.id));
        case 'playlist_create':
          return mockLibrary.playlistCreate(String(a.name), (a.parentId as number | null) ?? null, Boolean(a.isFolder));
        case 'playlist_rename':
          return mockLibrary.playlistRename(Number(a.id), String(a.name));
        case 'playlist_move':
          return mockLibrary.playlistMove(Number(a.id), (a.parentId as number | null) ?? null);
        case 'playlist_delete':
          return mockLibrary.playlistDelete(Number(a.id));
        case 'playlist_add_tracks':
          return mockLibrary.playlistAddTracks(Number(a.id), a.trackIds as number[]);
        case 'playlist_remove_tracks':
          return mockLibrary.playlistRemoveTracks(Number(a.id), a.trackIds as number[]);
        case 'playlist_move_tracks':
          return mockLibrary.playlistMoveTracks(Number(a.id), a.trackIds as number[], Number(a.to));
        case 'smart_lists':
          return mockLibrary.smartLists();
        case 'smart_create':
          return mockLibrary.smartCreate(String(a.name), String(a.query));
        case 'smart_update':
          return mockLibrary.smartUpdate(Number(a.id), (a.name as string | null) ?? null, (a.query as string | null) ?? null);
        case 'smart_delete':
          return mockLibrary.smartDelete(Number(a.id));
        case 'genre_suggest':
          return mockLibrary.suggestGenres();
        case 'garimpo_prepare': {
          // Decodificar o áudio leva um instante; o palpite em si é imediato.
          const o = a.options as { genre: number[]; bpm: { ids: number[] } | null };
          return new Promise((r) => setTimeout(() => r(mockLibrary.prepare(o.genre, o.bpm?.ids ?? [])), 350));
        }
        case 'track_drop':
          return mockLibrary.drop(Number(a.id));
        case 'suggestions_list':
          return mockLibrary.suggestions(String(a.field));
        case 'suggestions_accept':
          return mockLibrary.acceptSuggestions(a.ids as number[], a.value as string | null, a.confirm === true);
        case 'genre_confirm':
          return mockLibrary.setGenreState(a.ids as number[], 'confirmed');
        case 'genre_doubt':
          return mockLibrary.setGenreState(a.ids as number[], 'doubtful');
        case 'genre_model_status':
          return mockLibrary.modelStatus();
        case 'genre_model_refresh':
          return mockLibrary.modelRefresh();
        case 'genre_train_queue':
          return mockLibrary.trainQueue((a.exclude as number[]) ?? [], (a.focus as [string, string] | null) ?? null);
        case 'genre_train_card':
          return mockLibrary.trainCard(Number(a.id));
        case 'genre_odds':
          return mockLibrary.genreOdds(Number(a.id));
        case 'genre_untrain':
          return mockLibrary.untrain(a.ids as number[]);
        case 'genre_forget':
          return mockLibrary.forget(Number(a.genre));
        case 'genre_review':
          return mockLibrary.review();
        case 'genre_refine_queue':
          return mockLibrary.refineQueue(a.family == null ? null : Number(a.family));
        case 'genre_review_group':
          return mockLibrary.reviewGroup(Number(a.genre));
        case 'suggestions_reject':
          return mockLibrary.rejectSuggestions(a.ids as number[]);
        case 'export_preview':
          return mockLibrary.exportPreview(a.config as ExportConfig, String(a.rootName), (a.destination as string | null) ?? null);
        case 'export_start':
          void fakeExport(a.config as ExportConfig, String(a.destination));
          return null;
        case 'export_profiles':
          return mockLibrary.exportProfiles();
        case 'export_profile_create':
          return mockLibrary.exportProfileCreate(String(a.name), String(a.config), String(a.destination));
        case 'export_profile_update':
          return mockLibrary.exportProfileUpdate(Number(a.id), a.patch as ExportProfilePatch);
        case 'export_profile_delete':
          return mockLibrary.exportProfileDelete(Number(a.id));
        case 'export_cancel':
          return null;
        case 'rekordbox_export':
          return { tracks: 600, playlists: 24, path: String(a.output) };
        case 'integrations_list':
          return [
            { id: 'rekordbox', name: 'Rekordbox', available: false },
            { id: 'serato', name: 'Serato DJ', available: false },
            { id: 'virtualdj', name: 'VirtualDJ', available: false },
            { id: 'engine', name: 'Engine DJ', available: false },
            { id: 'traktor', name: 'Traktor', available: false },
          ];
        case 'track_beatgrid':
          return { first_beat_ms: 120 + (Number(a.track) % 7) * 11, phrase_start_ms: 120 + (Number(a.track) % 7) * 11 + 8 * 480 };
        case 'track_beatgrid_set':
          return { action: null, can_undo: true, can_redo: false };
        case 'cue_list':
          return mockLibrary.cues(Number(a.track));
        case 'cue_set_hot':
          return mockLibrary.cueOp('set_hot', a);
        case 'cue_add_memory':
          return mockLibrary.cueOp('add_memory', a);
        case 'cue_add_loop':
          return mockLibrary.cueOp('add_loop', a);
        case 'cue_update':
          return mockLibrary.cueOp('update', a);
        case 'cue_delete':
          return mockLibrary.cueOp('delete', a);
        case 'rekordbox_import_preview':
        case 'rekordbox_import_apply':
          return {
            total: 540,
            matched: 498,
            unmatched: 42,
            unmatched_samples: ['D:/Antigo/faixa 1.mp3', 'D:/Antigo/faixa 2.mp3'],
            tracks_changed: 310,
            fields_changed: 702,
            cues_new: 1180,
            can_undo: cmd === 'rekordbox_import_apply',
          };
        case 'folder_check':
          return {
            total: 120,
            known: 41,
            better: 6,
            same_or_worse: 0,
            new: 73,
            bytes_new: 73 * 9_000_000,
            samples: [
              { name: 'Fisher - Losing It.mp3', verdict: 'known' },
              { name: 'Mochakk - Jealous.wav', verdict: 'better' },
              { name: 'faixa nova.mp3', verdict: 'new' },
            ],
          };
        case 'tags_pending':
          return mockLibrary.pending();
        case 'tags_write':
          return fakeWriteTags((a.ids as number[] | null) ?? undefined);
        case 'tags_cancel':
          tagsCanceled = true;
          return null;
        case 'track_waveform':
          // Demora um pouco, como a geração real, para ver o estado "analisando".
          return new Promise((done) => setTimeout(() => done(mockLibrary.waveform(Number(a.id))), 900));
        case 'track_history':
          return mockLibrary.history(Number(a.id));
        case 'artwork_dir':
          return MOCK_ARTWORK_DIR;
        case 'artwork_info':
          return mockLibrary.artworkInfo(Number(a.track));
        case 'artwork_import_file':
          return mockLibrary.artworkAdd(Boolean(a.normalize));
        case 'artwork_import_bytes':
          return mockLibrary.artworkAdd(true);
        case 'artwork_from_folder':
          // Metade das pastas tem cover.jpg.
          return Number(a.id) % 2 ? mockLibrary.artworkAdd(Boolean(a.normalize)) : null;
        case 'artwork_normalize':
          return mockLibrary.artworkNormalize(a.ids as number[]);
        case 'artwork_cancel':
          return null;
        default:
          console.warn('[mock] comando sem simulação:', cmd, args);
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  // Sem disco no navegador: as capas do "cache" viram imagens SVG geradas.
  const internals = (globalThis as unknown as { __TAURI_INTERNALS__: { convertFileSrc: (p: string, s?: string) => string } })
    .__TAURI_INTERNALS__;
  const original = internals.convertFileSrc;
  internals.convertFileSrc = (p: string, s?: string) =>
    p.startsWith(MOCK_ARTWORK_DIR) ? mockCover(p) : original ? original(p, s) : p;
  console.info('[mock] backend simulado ativo');
}
