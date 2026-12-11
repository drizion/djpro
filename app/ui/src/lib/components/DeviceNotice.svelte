<!-- Aviso de dispositivos do projeto (issue #104): de quais discos as pastas dependem e quais são
     removíveis (pendrive, HD em USB). Aparece ao criar o projeto e ao adicionar pastas. -->
<script lang="ts">
  import Icon from './ui/Icon.svelte';
  import { t } from '../i18n';
  import { ipc, type ProjectDevice } from '../ipc';

  let { folders }: { folders: string[] } = $props();

  let devices = $state<ProjectDevice[]>([]);
  const removable = $derived(devices.filter((d) => d.removable).length);
  // Só vale avisar com removível ou com mais de um dispositivo; um disco fixo único é o normal.
  const show = $derived(removable > 0 || devices.length > 1);

  $effect(() => {
    const list = [...folders];
    if (!list.length) {
      devices = [];
      return;
    }
    let stale = false;
    ipc
      .projectDevices(list)
      .then((d) => {
        if (!stale) devices = d;
      })
      .catch(() => {
        if (!stale) devices = [];
      });
    return () => {
      stale = true;
    };
  });
</script>

{#if show}
  <section class="devices" aria-label={t('devices-title')}>
    <h2>{t('devices-title')}</h2>
    <p class="muted">{t('devices-explain')}</p>
    {#each devices as d (d.mount || d.folders[0])}
      <div class="dev" class:removable={d.removable}>
        <span class="ico"><Icon name="folder" /></span>
        <span class="name">
          <strong class="num">{d.label || d.mount || '—'}</strong>
          {#if d.mount && d.label && d.label !== d.mount}<span class="muted num"> · {d.mount}</span>{/if}
        </span>
        <span class="muted">{t('devices-folders', { count: d.folders.length })}</span>
        <span class="tag" class:warn={d.removable}>{t(d.removable ? 'devices-removable' : 'devices-fixed')}</span>
      </div>
    {/each}
    {#if removable}
      <p class="warn" role="note">{t('devices-warn', { count: removable })}</p>
      <p class="muted">{t('devices-tip')}</p>
    {/if}
  </section>
{/if}

<style>
  .devices {
    width: 600px;
    margin-top: 24px;
  }
  h2 {
    margin: 0 0 6px;
    font-size: 11px;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  p {
    margin: 0 0 10px;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12px;
  }
  .dev {
    display: grid;
    grid-template-columns: 24px 1fr auto auto;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 12px;
    margin-bottom: 6px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  .dev.removable {
    border-color: var(--warning);
  }
  .ico {
    display: flex;
    color: var(--accent);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    padding: 2px 8px;
    font-size: 11px;
    border-radius: 999px;
    background: var(--surface-3);
    color: var(--text-muted);
  }
  .tag.warn {
    background: var(--warning);
    color: var(--surface-0);
  }
  .warn {
    margin-top: 10px;
    color: var(--warning);
  }
</style>
