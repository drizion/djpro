<script lang="ts">
  import Home from './lib/screens/Home.svelte';
  import WizardFolder from './lib/screens/WizardFolder.svelte';
  import WizardResult from './lib/screens/WizardResult.svelte';
  import WizardScan from './lib/screens/WizardScan.svelte';
  import { router } from './lib/stores/router.svelte';
  import { workspace } from './lib/stores/workspace.svelte';
  import { t } from './lib/i18n';
</script>

{#if router.screen === 'wizard-folder'}
  <WizardFolder />
{:else if router.screen === 'wizard-scan'}
  <WizardScan />
{:else if router.screen === 'wizard-result'}
  <WizardResult />
{:else if router.screen === 'library' && workspace.current}
  <!-- Biblioteca: próxima etapa (spec §10). -->
  <main class="placeholder">
    <h1>{workspace.current.config.workspace.name}</h1>
    <p class="muted">{t('nav-library')}</p>
  </main>
{:else}
  <Home />
{/if}

<style>
  .placeholder {
    display: grid;
    place-content: center;
    height: 100vh;
    text-align: center;
  }
  .muted {
    color: var(--text-muted);
  }
</style>
