<script lang="ts">
  import ContextMenu from './lib/components/ContextMenu.svelte';
  import Toasts from './lib/components/Toasts.svelte';
  import Tour from './lib/components/Tour.svelte';
  import UpdateBanner from './lib/components/UpdateBanner.svelte';
  import { onMount } from 'svelte';
  import Queue from './lib/screens/Queue.svelte';
  import { startJobs } from './lib/stores/jobs.svelte';
  import { startAnalysisEvents } from './lib/stores/library.svelte';
  import { loadTelemetry } from './lib/stores/telemetry.svelte';
  import { startAutoUpdateCheck } from './lib/stores/update.svelte';
  import Home from './lib/screens/Home.svelte';
  import Settings from './lib/screens/Settings.svelte';
  import Garimpo from './lib/screens/Garimpo.svelte';
  import GenreRefine from './lib/screens/GenreRefine.svelte';
  import GenreReview from './lib/screens/GenreReview.svelte';
  import GenreTrain from './lib/screens/GenreTrain.svelte';
  import Integrations from './lib/screens/Integrations.svelte';
  import DeviceImport from './lib/screens/DeviceImport.svelte';
  import Pendrive from './lib/screens/Pendrive.svelte';
  import Export from './lib/screens/Export.svelte';
  import Conversion from './lib/screens/Conversion.svelte';
  import Duplicates from './lib/screens/Duplicates.svelte';
  import Library from './lib/screens/Library.svelte';
  import Reconnect from './lib/screens/Reconnect.svelte';
  import Consolidate from './lib/screens/Consolidate.svelte';
  import WizardFolder from './lib/screens/WizardFolder.svelte';
  import WizardResult from './lib/screens/WizardResult.svelte';
  import WizardScan from './lib/screens/WizardScan.svelte';
  import { router } from './lib/stores/router.svelte';
  import { workspace } from './lib/stores/workspace.svelte';

  onMount(() => {
    void loadTelemetry();
    void startJobs();
    void startAnalysisEvents();
    startAutoUpdateCheck();
  });

  /**
   * Desliga o preenchimento automático do navegador nos campos de texto. No WebView2 ele abre uma
   * lista de valores digitados antes (ex.: BPMs), que fica flutuando sobre a tela como se fosse
   * um painel e só some quando o campo é recriado.
   */
  function noAutofill(e: FocusEvent): void {
    const el = e.target;
    if ((el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) && !el.hasAttribute('autocomplete')) {
      el.setAttribute('autocomplete', 'off');
    }
  }
</script>

<svelte:window onfocusin={noAutofill} />

{#if router.screen === 'wizard-folder'}
  <WizardFolder />
{:else if router.screen === 'wizard-scan'}
  <WizardScan />
{:else if router.screen === 'wizard-result'}
  <WizardResult />
{:else if router.screen === 'settings'}
  <Settings />
{:else if router.screen === 'garimpo' && workspace.current}
  <Garimpo />
{:else if router.screen === 'train' && workspace.current}
  <GenreTrain />
{:else if router.screen === 'refine' && workspace.current}
  <GenreRefine />
{:else if router.screen === 'review' && workspace.current}
  <GenreReview />
{:else if router.screen === 'integrations' && workspace.current}
  <Integrations />
{:else if router.screen === 'pendrive' && workspace.current}
  <Pendrive />
{:else if router.screen === 'device-import' && workspace.current}
  <DeviceImport />
{:else if router.screen === 'export' && workspace.current}
  <Export />
{:else if router.screen === 'conversion' && workspace.current}
  <Conversion />
{:else if router.screen === 'duplicates' && workspace.current}
  <Duplicates />
{:else if router.screen === 'queue' && workspace.current}
  <Queue />
{:else if router.screen === 'reconnect' && workspace.current}
  <Reconnect />
{:else if router.screen === 'consolidate' && workspace.current}
  <Consolidate />
{:else if router.screen === 'library' && workspace.current}
  <Library />
{:else}
  <Home />
{/if}

<UpdateBanner />
<Toasts />
<Tour />
<ContextMenu />
