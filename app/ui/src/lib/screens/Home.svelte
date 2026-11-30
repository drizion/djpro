<!-- Tela inicial (spec §6.1, protótipo "01 · Início"). -->
<script lang="ts">
  import Icon from '../components/ui/Icon.svelte';
  import { t } from '../i18n';
  import { createWorkspace, forgetRecent, openPath, openWorkspace, recents, workspace } from '../stores/workspace.svelte';
</script>

<main class="home">
  <header>
    <div class="logo" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="40" height="40">
        <rect x="5" y="9" width="2" height="6" rx="1" />
        <rect x="9" y="6" width="2" height="12" rx="1" />
        <rect x="13" y="4" width="2" height="16" rx="1" />
        <rect x="17" y="8" width="2" height="8" rx="1" />
      </svg>
    </div>
    <h1>{t('app-name')}</h1>
  </header>
  <p class="tagline">{t('app-tagline')}</p>

  <div class="cards">
    <button class="card primary" onclick={createWorkspace}>
      <span class="illu"><Icon name="folderPlus" size={56} stroke={1.25} /></span>
      <strong>{t('home-new-workspace')}</strong>
      <span class="hint">{t('home-new-workspace-hint')}</span>
    </button>
    <button class="card" onclick={openWorkspace}>
      <span class="illu"><Icon name="file" size={56} stroke={1.25} /></span>
      <strong>{t('home-open-workspace')}</strong>
      <span class="hint">{t('home-open-workspace-hint')}</span>
    </button>
  </div>

  {#if workspace.error}
    <p class="error" role="alert">{workspace.error}</p>
  {/if}

  <section class="recent">
    <h2>{t('home-recent')}</h2>
    {#each recents.list as r (r.path)}
      <div class="recent-row">
        <button class="open" onclick={() => openPath(r.path)}>
          <Icon name="file" size={18} />
          <span class="nm">{r.name}</span>
          <span class="pth">{r.path}</span>
        </button>
        <button class="forget" aria-label={t('home-recent-forget')} title={t('home-recent-forget')} onclick={() => forgetRecent(r.path)}>
          <Icon name="x" size={12} />
        </button>
      </div>
    {:else}
      <p class="hint">{t('home-recent-empty')}</p>
    {/each}
  </section>

  <footer class="hint">{t('home-drop-hint')}</footer>
</main>

<style>
  .home {
    display: flex;
    flex-direction: column;
    align-items: center;
    height: 100%;
    padding-top: 120px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .logo {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 10px;
    background: var(--accent);
    fill: var(--accent-contrast);
  }
  h1 {
    margin: 0;
    font-size: 28px;
  }
  .tagline {
    color: var(--text-muted);
    font-size: 15px;
    margin: 12px 0 40px;
  }
  .cards {
    display: flex;
    gap: 40px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 320px;
    padding: 24px;
    text-align: left;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    cursor: pointer;
    transition: border-color 120ms;
  }
  .card:hover,
  .card.primary {
    border-color: var(--accent);
  }
  .illu {
    display: grid;
    place-items: center;
    height: 120px;
    margin-bottom: 12px;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--text-muted);
  }
  strong {
    font-size: 17px;
  }
  .hint {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .error {
    color: var(--danger);
  }
  .recent {
    width: 680px;
    margin-top: 40px;
  }
  h2 {
    font-size: 11px;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .recent-row {
    display: flex;
    align-items: center;
    gap: 4px;
    border-radius: var(--radius-md);
  }
  .recent-row:hover {
    background: var(--surface-1);
  }
  .open {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 8px 10px;
    background: none;
    border: 0;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .nm {
    font-weight: 600;
    font-size: 13.5px;
    white-space: nowrap;
  }
  .pth {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .forget {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    background: none;
    border: 0;
    border-radius: 4px;
    color: var(--text-dim);
    cursor: pointer;
    opacity: 0;
  }
  .recent-row:hover .forget,
  .forget:focus-visible {
    opacity: 1;
  }
  .forget:hover {
    color: var(--danger);
  }
  footer {
    margin-top: auto;
    padding-bottom: 32px;
  }
</style>
