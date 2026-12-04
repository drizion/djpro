/**
 * Dados de demonstração para o modo `?demo` (só desenvolvimento): uma biblioteca real exportada
 * para `public/demo/library.json` e as waveforms em `public/demo/wf/<id>.djw`. A pasta não vai
 * para o git. Serve para tirar imagens e vídeos do app com faixas de verdade.
 */
import type { TrackRow } from '../ipc';

export type DemoData = {
  genres: { id: number; name: string; color: string; favorite: boolean }[];
  tracks: TrackRow[];
  waveforms: number[];
  featured: number[];
  sources: string[];
};

export type DemoState = { data: DemoData; waveforms: Map<number, ArrayBuffer> };

declare global {
  // eslint-disable-next-line no-var
  var __DJPRO_DEMO__: DemoState | undefined;
}

export async function loadDemo(): Promise<void> {
  const data = (await (await fetch('/demo/library.json')).json()) as DemoData;
  const waveforms = new Map<number, ArrayBuffer>();
  await Promise.all(
    data.waveforms.map(async (id) => {
      const r = await fetch(`/demo/wf/${id}.djw`);
      if (r.ok) waveforms.set(id, await r.arrayBuffer());
    }),
  );
  globalThis.__DJPRO_DEMO__ = { data, waveforms };
}
