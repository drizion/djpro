import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

const root = fileURLToPath(new URL('../..', import.meta.url));

// Porta fixa: o Tauri espera o dev server em 1420 (ver tauri.conf.json).
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // Os .ftl ficam na raiz do repositório, compartilhados com o Rust.
    fs: { allow: [root] },
    watch: { ignored: ['**/src-tauri/**'] },
  },
  resolve: {
    alias: { $lib: fileURLToPath(new URL('./src/lib', import.meta.url)) },
  },
  build: { target: 'es2022', sourcemap: true },
  test: { environment: 'node' },
});
