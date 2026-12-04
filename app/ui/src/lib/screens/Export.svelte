<!-- Exportação (spec §9): monta a estrutura de pastas e o nome dos arquivos com blocos
     arrastáveis, mostra a prévia ao vivo com as músicas da biblioteca e copia para o destino.
     Perfis guardam configurações com nome; num destino já usado, só o que mudou é copiado. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import BlockList from '../components/BlockList.svelte';
  import ExportTree from '../components/ExportTree.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { fmt, t } from '../i18n';
  import { ipc, onExportEvents, type FolderBlock, type NameToken } from '../ipc';
  import {
    FOLDER_KINDS,
    NAME_KINDS,
    chooseDestination,
    defaultName,
    activeProfile,
    deleteProfile,
    exp,
    loadProfiles,
    newFolder,
    newToken,
    onExportDone,
    onExportProgress,
    presets,
    profileChanged,
    refreshPreview,
    renameProfile,
    saveProfileAs,
    selectProfile,
    startExport,
    updateProfile,
    type Preset,
  } from '../stores/export.svelte';
  import { onHistoryChange } from '../stores/library.svelte';

  let view = $state<'tree' | 'list'>('tree');

  onMount(() => {
    refreshPreview();
    void loadProfiles();
    // Desfazer/refazer pode recriar ou apagar um perfil.
    const offHistory = onHistoryChange(() => void loadProfiles());
    let off: (() => void) | undefined;
    void onExportEvents({
      progress: (p) => onExportProgress(p.done, p.total ?? 0),
      done: (d) => void onExportDone(d),
      failed: () =>
        void onExportDone({ copied: 0, unchanged: 0, replaced: 0, failed: [], canceled: false, bytes: 0, can_undo: false }),
    }).then((u) => (off = u));
    return () => {
      off?.();
      offHistory();
    };
  });

  /** Nome sendo digitado: perfil novo (`id = null`) ou renomeando um. */
  let naming = $state<{ id: number | null; name: string } | null>(null);

  async function commitName(): Promise<void> {
    const n = naming;
    naming = null;
    if (!n?.name.trim()) return;
    if (n.id === null) await saveProfileAs(n.name);
    else await renameProfile(n.id, n.name);
  }

  function nameKey(e: KeyboardEvent): void {
    if (e.key === 'Enter') void commitName();
    else if (e.key === 'Escape') naming = null;
  }

  function focus(el: HTMLInputElement): void {
    el.focus();
    el.select();
  }

  /** Quantas faixas a exportação vai copiar de fato (incremental: só novas e mudadas). */
  const toCopy = $derived(
    exp.preview?.incremental
      ? exp.preview.incremental.fresh + exp.preview.incremental.changed
      : (exp.preview?.total ?? 0),
  );
  const repeat = $derived(!!exp.preview?.incremental && exp.preview.incremental.fresh < (exp.preview?.total ?? 0));

  function applyPreset(p: Preset): void {
    exp.config.folders = presets[p]();
    refreshPreview();
  }

  const folderLabel = (k: string): string => t(`exp-folder-${k}`);
  const tokenLabel = (k: string): string => t(`exp-token-${k}`);

  /** Exemplo do nome com a primeira amostra da prévia. */
  const example = $derived(exp.preview?.samples[0]?.to.split('/').pop() ?? '');
  const warnings = $derived((exp.preview?.conflicts ?? 0) + (exp.preview?.too_long ?? 0));
</script>

<AppShell active="export">
  <div class="page">
    <section class="config">
      <h2>{t('exp-profile-title')}</h2>
      <div class="profile">
        {#if naming}
          <input
            class="pname"
            use:focus
            bind:value={naming.name}
            placeholder={t('exp-profile-name-placeholder')}
            aria-label={t('exp-profile-name-placeholder')}
            onkeydown={nameKey}
          />
          <Button kind="primary" disabled={!naming.name.trim()} onclick={commitName}>{t('exp-profile-save')}</Button>
          <Button kind="ghost" onclick={() => (naming = null)}>{t('exp-profile-cancel')}</Button>
        {:else}
          <select
            value={exp.profile ?? ''}
            onchange={(e) => selectProfile(e.currentTarget.value ? Number(e.currentTarget.value) : null)}
            aria-label={t('exp-profile-title')}
          >
            <option value="">{t('exp-profile-none')}</option>
            {#each exp.profiles as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
          </select>
          {#if activeProfile()}
            {@const p = activeProfile()!}
            {#if profileChanged()}
              <span class="changed">{t('exp-profile-changed')}</span>
              <Button kind="outline" icon="check" onclick={() => void updateProfile(p.id)}>{t('exp-profile-update')}</Button>
            {/if}
            <button class="tool" aria-label={t('exp-profile-rename')} title={t('exp-profile-rename')} onclick={() => (naming = { id: p.id, name: p.name })}>
              <Icon name="pencil" size={13} />
            </button>
            <button class="tool" aria-label={t('exp-profile-delete')} title={t('exp-profile-delete')} onclick={() => void deleteProfile(p.id)}>
              <Icon name="trash" size={13} />
            </button>
          {/if}
          <Button kind="ghost" icon="plus" onclick={() => (naming = { id: null, name: '' })}>{t('exp-profile-save-as')}</Button>
        {/if}
      </div>

      <h2>{t('exp-folders-title')}</h2>
      <BlockList
        bind:items={exp.config.folders}
        kinds={FOLDER_KINDS}
        make={newFolder}
        label={folderLabel}
        onchange={refreshPreview}
      >
        {#snippet body(item: FolderBlock)}
          {#if item.kind === 'bpm'}
            <select bind:value={item.size} onchange={refreshPreview} aria-label={t('exp-bpm-size')}>
              {#each [5, 10, 20] as s (s)}<option value={s}>{t('exp-bpm-step', { size: s })}</option>{/each}
            </select>
            <select bind:value={item.format} onchange={refreshPreview} aria-label={t('exp-bpm-format')}>
              <option value="range">120-129</option>
              <option value="label">120 BPM</option>
            </select>
          {:else if item.kind === 'key'}
            <select bind:value={item.notation} onchange={refreshPreview} aria-label={t('exp-key-notation')}>
              <option value="camelot">Camelot (8A)</option>
              <option value="musical">Musical (Am)</option>
            </select>
          {:else if item.kind === 'text'}
            <input bind:value={item.text} oninput={refreshPreview} placeholder={t('exp-text-placeholder')} />
          {:else if item.kind === 'original'}
            <span>{t('exp-original-hint')}</span>
          {:else}
            <label class="unknown">
              {t('exp-unknown-label')}
              <input bind:value={item.unknown} oninput={refreshPreview} />
            </label>
          {/if}
        {/snippet}
      </BlockList>
      <div class="presets">
        <span class="muted">{t('exp-shortcuts')}</span>
        {#each Object.keys(presets) as p (p)}
          <button onclick={() => applyPreset(p as Preset)}>{t(`exp-preset-${p}`)}</button>
        {/each}
      </div>

      <h2>{t('exp-name-title')}</h2>
      <BlockList
        bind:items={exp.config.name}
        kinds={NAME_KINDS}
        make={newToken}
        label={tokenLabel}
        onchange={refreshPreview}
      >
        {#snippet body(item: NameToken)}
          {#if item.kind === 'bpm'}
            <label>{t('exp-bpm-pad')} <input class="narrow" type="number" min="0" max="4" bind:value={item.pad} oninput={refreshPreview} /></label>
            <label>{t('exp-bpm-decimals')} <input class="narrow" type="number" min="0" max="2" bind:value={item.decimals} oninput={refreshPreview} /></label>
          {:else if item.kind === 'key'}
            <select bind:value={item.notation} onchange={refreshPreview} aria-label={t('exp-key-notation')}>
              <option value="camelot">Camelot (8A)</option>
              <option value="musical">Musical (Am)</option>
            </select>
          {:else if item.kind === 'sep' || item.kind === 'text'}
            <input class="mono" bind:value={item.text} oninput={refreshPreview} aria-label={tokenLabel(item.kind)} />
          {/if}
        {/snippet}
      </BlockList>
      <div class="presets">
        <button onclick={() => ((exp.config.name = defaultName()), refreshPreview())}>{t('exp-name-reset')}</button>
      </div>
      <p class="example">{t('exp-example')} <code>{example || '—'}</code></p>

      <h2>{t('exp-destination')}</h2>
      <div class="dest">
        <Button kind="outline" icon="folder" onclick={chooseDestination}>{t('exp-choose')}</Button>
        <code class="path">{exp.destination || t('exp-destination-placeholder')}</code>
      </div>
    </section>

    <section class="preview">
      <header>
        <h2>{t('exp-preview')}</h2>
        <span class="tabs">
          <button class:on={view === 'tree'} onclick={() => (view = 'tree')}>{t('exp-view-tree')}</button>
          <button class:on={view === 'list'} onclick={() => (view = 'list')}>{t('exp-view-list')}</button>
        </span>
      </header>

      {#if exp.preview}
        <p class="summary num">
          {t('exp-summary', { count: fmt.number(exp.preview.total), size: fmt.bytes(exp.preview.bytes) })}
        </p>
        {#if exp.preview.incremental}
          {@const inc = exp.preview.incremental}
          <p class="inc num">
            <span class="muted">{t('exp-inc-title')}</span>
            {#if inc.fresh}<span class="fresh">{t('exp-inc-fresh', { count: inc.fresh })}</span>{/if}
            {#if inc.unchanged}<span>{inc.fresh ? '· ' : ''}{t('exp-inc-unchanged', { count: inc.unchanged })}</span>{/if}
            {#if inc.changed}<span class="changed">· {t('exp-inc-changed', { count: inc.changed })}</span>{/if}
            {#if inc.blocked}<span class="blocked">· {t('exp-inc-blocked', { count: inc.blocked })}</span>{/if}
          </p>
        {/if}
        {#if warnings}
          <p class="warn">
            <Icon name="alert" size={14} />
            {#if exp.preview.conflicts}{t('exp-conflicts', { count: exp.preview.conflicts })}{/if}
            {#if exp.preview.too_long}{t('exp-too-long', { count: exp.preview.too_long })}{/if}
          </p>
        {/if}
        <div class="box" class:dim={exp.loading}>
          {#if view === 'tree'}
            <ExportTree node={exp.preview.tree} />
          {:else}
            <table>
              <tbody>
                {#each exp.preview.samples as s (s.from + s.to)}
                  <tr><td class="from">{s.from}</td><td class="arrow">→</td><td class="to">{s.to}</td></tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </div>
      {:else}
        <p class="muted">{t('exp-loading')}</p>
      {/if}

      <footer>
        {#if exp.progress}
          <progress max={exp.progress.total || 1} value={exp.progress.done}></progress>
          <span class="muted num">{exp.progress.done} / {exp.progress.total}</span>
          <Button kind="ghost" onclick={() => ipc.exportCancel()}>{t('dup-sig-cancel')}</Button>
        {:else}
          {#if repeat && !toCopy}
            <span class="uptodate"><Icon name="check" size={14} /> {t('exp-up-to-date')}</span>
          {:else}
            <Button kind="primary" icon="export" disabled={!exp.destination || !toCopy} onclick={startExport}>
              {repeat ? t('exp-update', { count: toCopy }) : t('exp-start', { count: toCopy })}
            </Button>
          {/if}
        {/if}
      </footer>

      {#if exp.result}
        <div class="result">
          <p><Icon name="check" /> <strong>{t('exp-done', { count: exp.result.copied })}</strong>
            {#if exp.result.unchanged}<span class="muted">· {t('exp-unchanged', { count: exp.result.unchanged })}</span>{/if}</p>
          {#if exp.result.replaced}<p class="muted">{t('exp-replaced', { count: exp.result.replaced })}</p>{/if}
          {#if exp.result.failed.length}
            <p class="warn"><Icon name="alert" size={14} /> {t('exp-failed', { count: exp.result.failed.length })}</p>
          {/if}
          {#if exp.result.copied}<p class="muted">{t('exp-undo-hint')}</p>{/if}
        </div>
      {/if}
    </section>
  </div>
</AppShell>

<style>
  .page {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    gap: 20px;
    height: 100%;
    padding: 16px 24px;
  }
  .config,
  .preview {
    min-height: 0;
    overflow-y: auto;
  }
  h2 {
    margin: 14px 0 8px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  h2:first-child {
    margin-top: 0;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12px;
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
  }
  .presets button {
    padding: 2px 10px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 11.5px;
    cursor: pointer;
  }
  .presets button:hover {
    color: var(--accent);
    border-color: var(--accent);
  }
  :global(.config select),
  :global(.config input) {
    height: 24px;
    padding: 0 6px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 11.5px;
  }
  :global(.config input.narrow) {
    width: 44px;
  }
  :global(.config input.mono) {
    width: 90px;
    font-family: var(--font-mono);
  }
  .profile {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .profile select {
    height: 32px;
    min-width: 180px;
    font-size: 12.5px;
  }
  :global(.config input.pname) {
    flex: 1;
    min-width: 200px;
    height: 32px;
    font-size: 12.5px;
  }
  .tool {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    color: var(--text-muted);
    cursor: pointer;
  }
  .tool:hover {
    color: var(--accent);
    border-color: var(--border);
  }
  .changed {
    font-size: 11.5px;
    color: var(--warning);
  }
  .uptodate {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    font-size: 12.5px;
    color: var(--success);
  }
  .inc {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0 0 6px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .inc .fresh {
    color: var(--success);
  }
  .inc .blocked {
    color: var(--danger);
  }
  .unknown {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .example {
    margin: 10px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }
  code {
    font: 12px var(--font-mono);
    color: var(--text);
  }
  .dest {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .path {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text-muted);
  }
  .preview {
    display: flex;
    flex-direction: column;
    padding-left: 20px;
    border-left: 1px solid var(--border);
  }
  .preview header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .preview header h2 {
    margin: 0 0 8px;
  }
  .tabs {
    display: flex;
    gap: 4px;
  }
  .tabs button {
    padding: 2px 10px;
    background: none;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 11.5px;
    cursor: pointer;
  }
  .tabs button.on {
    color: var(--accent);
    border-color: var(--accent);
  }
  .summary {
    margin: 0 0 6px;
    font-size: 12.5px;
    color: var(--text-muted);
  }
  .warn {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 6px;
    font-size: 12px;
    color: var(--warning);
  }
  .box {
    flex: 1;
    min-height: 120px;
    overflow-y: auto;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    padding: 6px 0;
  }
  .box.dim {
    opacity: 0.6;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 11.5px;
  }
  td {
    padding: 4px 8px;
    font-family: var(--font-mono);
  }
  .from {
    color: var(--text-muted);
  }
  .arrow {
    color: var(--text-dim);
  }
  .to {
    color: var(--success);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 12px;
  }
  footer progress {
    flex: 1;
    height: 8px;
    accent-color: var(--accent);
  }
  .result {
    margin-top: 12px;
    padding: 10px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 13px;
  }
  .result p {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 4px;
  }
</style>
