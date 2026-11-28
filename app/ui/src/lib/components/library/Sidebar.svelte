<!-- Navegação lateral da biblioteca (protótipo 04): visões, gêneros e pastas. -->
<script lang="ts">
  let { onmanage }: { onmanage: () => void } = $props();

  import Icon, { type IconName } from '../ui/Icon.svelte';
  import { fmt, t } from '../../i18n';
  import type { View } from '../../ipc';
  import { lib, setView } from '../../stores/library.svelte';
  import { sourceAbsolute, workspace } from '../../stores/workspace.svelte';

  const views = $derived<{ view: View; key: string; icon: IconName; count: number | undefined; warn?: boolean }[]>([
    { view: 'all', key: 'lib-view-all', icon: 'music', count: lib.stats?.total },
    { view: 'no-genre', key: 'lib-view-no-genre', icon: 'alert', count: lib.stats?.missing_genre, warn: true },
    { view: 'no-bpm', key: 'lib-view-no-bpm', icon: 'waveform', count: lib.stats?.missing_bpm, warn: true },
    { view: 'dirty', key: 'lib-view-dirty', icon: 'pencil', count: lib.pending },
    { view: 'review', key: 'lib-view-review', icon: 'trash', count: undefined },
    { view: 'unreadable', key: 'lib-view-unreadable', icon: 'x', count: lib.stats?.corrupt },
    { view: 'missing', key: 'lib-view-missing', icon: 'trash', count: lib.stats?.missing_files },
  ]);

  const visibleViews = $derived(
    views.filter((v) => v.view === 'all' || v.view === 'no-genre' || v.view === 'no-bpm' || v.view === 'dirty' || v.view === 'review' || (v.count ?? 0) > 0),
  );
</script>

<aside>
  <h3>{t('lib-section-library')}</h3>
  {#each visibleViews as v (v.view)}
    <button
      class:on={lib.query.view === v.view && lib.query.genre === null}
      onclick={() => setView(v.view)}
    >
      <span class="ico" class:warn={v.warn}><Icon name={v.icon} /></span>
      {t(v.key)}
      {#if v.count !== undefined}<span class="n num">{fmt.number(v.count)}</span>{/if}
    </button>
  {/each}

  {#if lib.genres.length}
    <h3 class="with-action">
      {t('lib-section-genres')}
      <button class="manage" aria-label={t('genres-manage')} title={t('genres-manage')} onclick={onmanage}>
        <Icon name="settings" size={13} />
      </button>
    </h3>
    {#each lib.genres as g (g.id)}
      <button class:on={lib.query.genre === g.id} onclick={() => setView('all', g.id)}>
        <span class="dot" style:background={g.color}></span>
        {g.name}
        <span class="n num">{fmt.number(g.tracks)}</span>
      </button>
    {/each}
  {/if}

  {#if workspace.current?.config.sources.length}
    <h3>{t('lib-section-folders')}</h3>
    {#each workspace.current.config.sources as _, i (i)}
      <div class="folder"><Icon name="folder" /> <span>{sourceAbsolute(i)}</span></div>
    {/each}
  {/if}
</aside>

<style>
  aside {
    height: 100%;
    overflow-y: auto;
    padding: 6px 8px 16px;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  h3 {
    margin: 16px 8px 6px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  h3.with-action {
    display: flex;
    align-items: center;
  }
  h3 .manage {
    width: auto;
    margin-left: auto;
    height: auto;
    padding: 2px;
    background: none;
    color: var(--text-dim);
  }
  h3 .manage:hover {
    color: var(--accent);
    background: none;
  }
  button,
  .folder {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 28px;
    padding: 0 8px;
    background: none;
    border: 0;
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
  }
  button:hover {
    background: var(--surface-2);
  }
  button.on {
    background: var(--surface-3);
    color: var(--text);
    font-weight: 600;
  }
  button.on .ico {
    color: var(--accent);
  }
  .ico {
    display: flex;
  }
  .ico.warn {
    color: var(--warning);
  }
  .dot {
    width: 8px;
    height: 8px;
    margin: 0 4px;
    border-radius: 50%;
    flex: none;
  }
  .n {
    margin-left: auto;
    color: var(--text-dim);
    font-size: 11px;
  }
  .folder {
    cursor: default;
  }
  .folder span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
