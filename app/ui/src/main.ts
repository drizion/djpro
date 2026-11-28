import '@fontsource/inter-tight/400.css';
import '@fontsource/inter-tight/500.css';
import '@fontsource/inter-tight/600.css';
import '@fontsource/inter-tight/700.css';
import '@fontsource/jetbrains-mono/400.css';
import '@fontsource/jetbrains-mono/600.css';
import './lib/styles/global.css';

import { mount } from 'svelte';
import App from './App.svelte';
import { applyTheme } from './lib/themes';
import { estudioEscuro } from './lib/themes/builtin';

applyTheme(estudioEscuro);

// `?mock` em desenvolvimento: backend simulado para trabalhar na UI pelo navegador.
if (import.meta.env.DEV && new URLSearchParams(location.search).has('mock')) {
  const { installMockBackend } = await import('./lib/dev/mock');
  installMockBackend();
}

const target = document.getElementById('app');
if (!target) throw new Error('#app não encontrado');

export default mount(App, { target });
