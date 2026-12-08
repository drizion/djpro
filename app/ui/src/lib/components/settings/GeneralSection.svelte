<!-- Ajustes › Geral: versão e atualização, relatórios anônimos e passeio de boas-vindas. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from '../ui/Button.svelte';
  import Card from './Card.svelte';
  import Row from './Row.svelte';
  import Toggle from './Toggle.svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { telemetry, loadTelemetry, setTelemetry } from '../../stores/telemetry.svelte';
  import { usage, loadUsage, setUsage } from '../../stores/usage.svelte';
  import { checkForUpdates, installUpdate, openReleases, restartApp, upd } from '../../stores/update.svelte';
  import { startTour } from '../../stores/tour.svelte';
  import { go } from '../../stores/router.svelte';
  import { workspace } from '../../stores/workspace.svelte';

  let version = $state('');
  onMount(() => {
    void loadTelemetry();
    void loadUsage();
    void ipc.appInfo().then((i) => (version = i.version)).catch(() => {});
  });
</script>

<div class="col">
  <Card title={t('settings-about-title')}>
    <Row label={t('settings-version', { version: version || '…' })} hint={t('settings-update-hint')}>
      {#if upd.status === 'available' && upd.info}
        <span class="muted">{t('settings-update-available', { version: upd.info.version })}</span>
        {#if upd.info.can_install}
          <Button kind="primary" onclick={installUpdate}>{t('update-install')}</Button>
        {:else}
          <Button kind="primary" onclick={openReleases}>{t('update-open-page')}</Button>
        {/if}
      {:else if upd.status === 'downloading'}
        <span class="muted">{t('update-downloading')} {upd.progress === null ? '' : `${upd.progress}%`}</span>
      {:else if upd.status === 'ready'}
        <span class="muted">{t('update-ready')}</span>
        <Button kind="primary" onclick={restartApp}>{t('update-restart')}</Button>
      {:else}
        <Button kind="outline" disabled={upd.status === 'checking'} onclick={() => checkForUpdates(true)}>
          {upd.status === 'checking' ? t('settings-update-checking') : t('settings-update-check')}
        </Button>
      {/if}
    </Row>
  </Card>

  {#if telemetry.available || usage.available}
    <Card title={t('settings-privacy-title')}>
      {#if telemetry.available}
        <Row label={t('tour-reports')} hint={t('settings-reports-hint')}>
          <Toggle checked={telemetry.consent === 'on'} label={t('tour-reports')} onchange={(on) => setTelemetry(on)} />
        </Row>
      {/if}
      {#if usage.available}
        <Row label={t('tour-usage')} hint={t('settings-usage-hint')}>
          <Toggle checked={usage.consent === 'on'} label={t('tour-usage')} onchange={(on) => setUsage(on)} />
        </Row>
      {/if}
    </Card>
  {/if}

  <Card>
    <Row label={t('settings-tour-title')} hint={t('settings-tour-hint')}>
      <Button
        kind="outline"
        disabled={!workspace.current}
        onclick={() => {
          go('library');
          void startTour();
        }}
      >
        {t('settings-tour-open')}
      </Button>
    </Row>
  </Card>
</div>

<style>
  .col {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
</style>
