import '@fontsource/inter-tight/400.css';
import '@fontsource/inter-tight/500.css';
import '@fontsource/inter-tight/600.css';
import '@fontsource/inter-tight/700.css';
import '@fontsource/jetbrains-mono/400.css';
import '@fontsource/jetbrains-mono/600.css';
import './lib/styles/global.css';

import { mount } from 'svelte';
import App from './App.svelte';
import { initTheme } from './lib/stores/theme.svelte';
import { installErrorHooks } from './lib/stores/telemetry.svelte';
import { installNativeFeel } from './lib/native';

initTheme();
installErrorHooks();
installNativeFeel();

// `?mock` em desenvolvimento: backend simulado para trabalhar na UI pelo navegador.
// `?demo` faz o mesmo com uma biblioteca real exportada para `public/demo/` (só local, fora do git).
const params = new URLSearchParams(location.search);
if (import.meta.env.DEV && (params.has('mock') || params.has('demo'))) {
  if (params.has('demo')) {
    const { loadDemo } = await import('./lib/dev/demo');
    await loadDemo();
  }
  const { installMockBackend } = await import('./lib/dev/mock');
  installMockBackend();
}

const target = document.getElementById('app');
if (!target) throw new Error('#app não encontrado');

export default mount(App, { target });
