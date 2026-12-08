<!-- Ajustes (spec §15.2): navegação por seções à esquerda e uma seção por vez à direita
     (Geral, Aparência, Automação, Recursos experimentais e Chave do pendrive). -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import ExperimentalSettings from '../components/ExperimentalSettings.svelte';
  import GeneralSection from '../components/settings/GeneralSection.svelte';
  import AppearanceSection from '../components/settings/AppearanceSection.svelte';
  import AutomationSection from '../components/settings/AutomationSection.svelte';
  import { t } from '../i18n';
  import { isExperimentalOn, loadExperimental } from '../stores/pendrive.svelte';
  import { settingsNav, type SettingsSection } from '../stores/settingsNav.svelte';

  onMount(() => {
    void loadExperimental();
  });

  const keyVisible = $derived(isExperimentalOn('pendrive'));

  const sections = $derived<{ id: SettingsSection; key: string }[]>([
    { id: 'general', key: 'settings-nav-general' },
    { id: 'appearance', key: 'settings-nav-appearance' },
    { id: 'automation', key: 'settings-nav-automation' },
    { id: 'experimental', key: 'settings-nav-experimental' },
    ...(keyVisible ? [{ id: 'key' as const, key: 'settings-nav-key' }] : []),
  ]);

  // Se o Pendrive DJPro for desligado, a seção da chave some: volta para os recursos.
  const current = $derived<SettingsSection>(settingsNav.section === 'key' && !keyVisible ? 'experimental' : settingsNav.section);
</script>

<AppShell active="settings">
  <div class="settings">
    <nav aria-label={t('nav-settings')}>
      <h1>{t('nav-settings')}</h1>
      {#each sections as s (s.id)}
        <button class:on={s.id === current} aria-current={s.id === current ? 'page' : undefined} onclick={() => (settingsNav.section = s.id)}>
          {t(s.key)}
        </button>
      {/each}
    </nav>

    <main>
      <header>
        <h2>{t(`settings-nav-${current}`)}</h2>
        <p>{current === 'key' ? t('pd-key-intro') : t(`settings-intro-${current}`)}</p>
      </header>
      {#if current === 'general'}
        <GeneralSection />
      {:else if current === 'appearance'}
        <AppearanceSection />
      {:else if current === 'automation'}
        <AutomationSection />
      {:else if current === 'experimental'}
        <ExperimentalSettings part="features" />
      {:else}
        <ExperimentalSettings part="key" />
      {/if}
    </main>
  </div>
</AppShell>

<style>
  .settings {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  nav {
    flex: none;
    width: 240px;
    padding: 20px 10px;
    border-right: 1px solid var(--border);
    overflow-y: auto;
  }
  h1 {
    margin: 0;
    padding: 0 10px 18px;
    font-size: 18px;
    font-weight: 700;
  }
  nav button {
    display: flex;
    align-items: center;
    width: 100%;
    height: 30px;
    margin-bottom: 4px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
  }
  nav button:hover {
    background: var(--surface-2);
  }
  nav button.on {
    background: var(--surface-3);
    color: var(--text);
    font-weight: 600;
  }
  main {
    flex: 1;
    min-width: 0;
    padding: 24px 32px 40px;
    overflow-y: auto;
  }
  header {
    max-width: 1100px;
    margin-bottom: 18px;
  }
  header h2 {
    margin: 0;
    font-size: 22px;
    font-weight: 700;
  }
  header p {
    margin: 6px 0 0;
    max-width: 640px;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.5;
  }
  /* Só o conteúdo das seções é limitado; overlays de modal (.backdrop,
     position: fixed) também são filhos diretos e precisam cobrir a janela toda. */
  main > :global(div:not(.backdrop)) {
    max-width: 1100px;
  }
</style>
