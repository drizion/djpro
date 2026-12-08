<!-- Moldura das telas principais: barra superior com abas, conteúdo e barra de status
     (protótipo 04). Abas de funções ainda não implementadas aparecem desabilitadas. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon, { type IconName } from './ui/Icon.svelte';
  import Logo from './Logo.svelte';
  import { t } from '../i18n';
  import { go } from '../stores/router.svelte';
  import { workspace } from '../stores/workspace.svelte';
  import { lib, redo, undo } from '../stores/library.svelte';
  import { queuedJobs, runningCount } from '../stores/jobs.svelte';

  const running = $derived(runningCount());
  const waiting = $derived(queuedJobs().length);

  let { active, children, status }: { active: string; children: Snippet; status?: Snippet } = $props();

  const tabs: { id: string; key: string; icon: IconName; ready: boolean }[] = [
    { id: 'library', key: 'nav-library', icon: 'list', ready: true },
    { id: 'garimpo', key: 'nav-garimpo', icon: 'headphones', ready: true },
    { id: 'conversion', key: 'nav-conversion', icon: 'convert', ready: true },
    { id: 'export', key: 'nav-export', icon: 'export', ready: true },
    { id: 'duplicates', key: 'nav-duplicates', icon: 'dup', ready: true },
    { id: 'integrations', key: 'nav-integrations', icon: 'plug', ready: true },
  ];
</script>

<div class="shell">
  <header class="top">
    <Logo size={24} />
    <strong>{t('app-name')}</strong>
    <span class="sep"></span>
    <Icon name="file" />
    <span class="file">{workspace.current?.config.workspace.name}.djpro</span>

    <nav>
      {#each tabs as tab (tab.id)}
        <button
          class:on={tab.id === active}
          data-tour="nav-{tab.id}"
          disabled={!tab.ready}
          title={tab.ready ? t(tab.key) : t('soon')}
          aria-label={t(tab.key)}
          onclick={() => tab.id !== active && go(['duplicates', 'conversion', 'export', 'integrations', 'garimpo'].includes(tab.id) ? (tab.id as 'duplicates') : 'library')}
        >
          <Icon name={tab.icon} />
          <span class="lbl">{t(tab.key)}</span>
        </button>
      {/each}
    </nav>

    <div class="right">
      <button
        class="icon queue"
        class:on={active === 'queue'}
        data-tour="nav-queue"
        title={running > 0 ? t('queue-nav-running', { count: running }) + (waiting > 0 ? ' · ' + t('queue-nav-queued', { count: waiting }) : '') : waiting > 0 ? t('queue-nav-queued', { count: waiting }) : t('queue-title')}
        aria-label={t('queue-title')}
        onclick={() => active !== 'queue' && go('queue')}
      >
        <Icon name="activity" />
        {#if running + waiting > 0}<span class="badge" aria-hidden="true">{running + waiting}</span>{/if}
      </button>
      <button class="icon" class:on={active === 'settings'} title={t('nav-settings')} aria-label={t('nav-settings')} onclick={() => go('settings')}>
        <Icon name="settings" />
      </button>
      <button class="icon" disabled={!lib.canUndo} title="{t('action-undo')} (Ctrl+Z)" onclick={undo}>
        <Icon name="undo" />
      </button>
      <button class="icon" disabled={!lib.canRedo} title="{t('action-redo')} (Ctrl+Shift+Z)" onclick={redo}>
        <Icon name="redo" />
      </button>
    </div>
  </header>

  <div class="content">{@render children()}</div>

  <footer class="status">
    {#if status}{@render status()}{/if}
    <span class="hint">Ctrl+Z {t('action-undo').toLowerCase()} · Ctrl+Shift+Z {t('action-redo').toLowerCase()}</span>
  </footer>
</div>

<style>
  .shell {
    min-width: 0;
    display: grid;
    grid-template-rows: 48px 1fr 28px;
    height: 100%;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 16px;
    min-width: 0;
    overflow: hidden;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
    color: var(--text-muted);
  }
  .top strong {
    color: var(--text);
    font-size: 15px;
  }
  .sep {
    width: 1px;
    height: 20px;
    margin: 0 4px;
    background: var(--border);
  }
  .file {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .top > :global(*) {
    flex-shrink: 0;
  }
  .top > .file {
    flex-shrink: 1;
  }
  nav {
    display: flex;
    gap: 4px;
    margin-left: 24px;
  }
  /* Janela estreita: as abas ficam só com o ícone (o nome aparece na dica). */
  @media (max-width: 1100px) {
    nav .lbl {
      display: none;
    }
    nav button {
      padding: 0 9px;
    }
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    background: none;
    border: 0;
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font-weight: 500;
    cursor: pointer;
  }
  nav button.on {
    background: var(--surface-3);
    color: var(--text);
    font-weight: 600;
  }
  nav button.on :global(svg) {
    color: var(--accent);
  }
  nav button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .right {
    display: flex;
    gap: 4px;
    margin-left: auto;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    background: none;
    border: 0;
    border-radius: var(--radius-md);
    color: var(--text-muted);
    cursor: pointer;
  }
  .icon.on {
    color: var(--accent);
  }
  .queue {
    position: relative;
  }
  /* Indicador de processos em andamento (mesmo laranja do tema). */
  .badge {
    position: absolute;
    top: 1px;
    right: 0;
    min-width: 15px;
    height: 15px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 10px;
    font-weight: 700;
    line-height: 15px;
    text-align: center;
  }
  .icon:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text);
  }
  .icon:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .content {
    min-height: 0;
    overflow: hidden;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 14px;
    background: var(--surface-1);
    border-top: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 11.5px;
  }
  .hint {
    margin-left: auto;
    color: var(--text-dim);
  }
</style>
