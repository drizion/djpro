<!-- Aviso de versão nova (canto inferior esquerdo): baixa e instala pelo próprio app. -->
<script lang="ts">
  import Button from './ui/Button.svelte';
  import Icon from './ui/Icon.svelte';
  import { t } from '../i18n';
  import { dismissUpdate, installUpdate, openReleases, restartApp, upd } from '../stores/update.svelte';

  const show = $derived(upd.banner && upd.info !== null && ['available', 'downloading', 'ready'].includes(upd.status));
</script>

{#if show && upd.info}
  <div class="update" role="status" aria-live="polite">
    <span class="ico"><Icon name="sparkle" size={18} /></span>
    <div class="body">
      <strong>{t('update-title', { version: upd.info.version })}</strong>
      {#if upd.status === 'available'}
        <p>{upd.info.can_install ? t('update-text', { current: upd.info.current }) : t('update-manual')}</p>
        <div class="row">
          {#if upd.info.can_install}
            <Button kind="primary" onclick={installUpdate}>{t('update-install')}</Button>
          {:else}
            <Button kind="primary" onclick={openReleases}>{t('update-open-page')}</Button>
          {/if}
          <Button kind="ghost" onclick={dismissUpdate}>{t('update-later')}</Button>
        </div>
      {:else if upd.status === 'downloading'}
        <p>{t('update-downloading')}</p>
        <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={upd.progress ?? undefined}>
          <i class:indeterminate={upd.progress === null} style:width={upd.progress === null ? '40%' : `${upd.progress}%`}></i>
        </div>
      {:else}
        <p>{t('update-ready')}</p>
        <div class="row">
          <Button kind="primary" onclick={restartApp}>{t('update-restart')}</Button>
          <Button kind="ghost" onclick={dismissUpdate}>{t('update-later')}</Button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .update {
    position: fixed;
    left: 20px;
    bottom: 40px;
    z-index: 60;
    display: flex;
    gap: 12px;
    width: 340px;
    padding: 14px;
    background: var(--surface-3);
    border: 1px solid var(--accent);
    border-radius: var(--radius-md);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.4);
    animation: in 160ms ease-out;
  }
  .ico {
    color: var(--accent);
    margin-top: 1px;
  }
  .body {
    min-width: 0;
    flex: 1;
  }
  strong {
    color: var(--text);
  }
  p {
    margin: 4px 0 10px;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.45;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface-1);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 160ms linear;
  }
  .bar i.indeterminate {
    animation: slide 1.1s ease-in-out infinite alternate;
  }
  @keyframes slide {
    from { margin-left: 0; }
    to { margin-left: 60%; }
  }
  @keyframes in {
    from { opacity: 0; transform: translateY(6px); }
  }
</style>
