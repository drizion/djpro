<!-- Ajustes (spec §15.2): temas embutidos e paletas próprias, com editor de cores, aviso de
     contraste e exportar/importar como texto. -->
<script lang="ts">
  import AppShell from '../components/AppShell.svelte';
  import ExperimentalSettings from '../components/ExperimentalSettings.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { t } from '../i18n';
  import type { Theme, ThemeColors } from '../themes';
  import { onMount } from 'svelte';
  import { ipc, type BpmCount } from '../ipc';
  import { BPM_BATCH_CONFIDENCE, bpmPref, setBpmConfidence, toggleFavoriteBpm } from '../stores/library.svelte';
  import { toast } from '../stores/toast.svelte';
  import { telemetry, loadTelemetry, setTelemetry } from '../stores/telemetry.svelte';
  import { usage, loadUsage, setUsage } from '../stores/usage.svelte';
  import { analysis, setAutoAnalyze, startAnalysis } from '../stores/analysis.svelte';
  import { checkForUpdates, installUpdate, openReleases, restartApp, upd } from '../stores/update.svelte';
  import { startTour } from '../stores/tour.svelte';
  import { go } from '../stores/router.svelte';
  import { workspace } from '../stores/workspace.svelte';
  import {
    TOKENS,
    activeTheme,
    allThemes,
    contrastIssues,
    duplicate,
    exportTheme,
    importTheme,
    isBuiltin,
    remove,
    rename,
    setActive,
    setColor,
  } from '../stores/theme.svelte';

  // BPMs favoritos: lista própria + sugestões tiradas das faixas que já têm BPM.
  let favText = $state('');
  let common = $state<BpmCount[]>([]);
  let version = $state('');
  onMount(() => {
    void loadTelemetry();
    void loadUsage();
    void ipc.appInfo().then((i) => (version = i.version)).catch(() => {});
    void ipc.bpmCommon(8).then((c) => (common = c)).catch(() => {});
  });

  function addFavorite(): void {
    const n = Number(favText.replace(',', '.'));
    favText = '';
    if (n >= 30 && n <= 320 && !bpmPref.favorites.includes(Math.round(n * 100) / 100)) toggleFavoriteBpm(n);
  }

  let importText = $state('');
  let showExport = $state(false);

  const active = $derived(activeTheme());
  const custom = $derived(!isBuiltin(active.id));
  const issues = $derived(contrastIssues(active));

  const label = (th: Theme): string => (isBuiltin(th.id) ? t(th.name) : th.name);

  /** Fatias do editor: cada grupo mostra os tokens relacionados. */
  const groups: { key: string; tokens: (keyof ThemeColors)[] }[] = [
    { key: 'surfaces', tokens: ['bg', 'surface-1', 'surface-2', 'surface-3', 'border'] },
    { key: 'text', tokens: ['text', 'text-muted', 'text-dim'] },
    { key: 'accent', tokens: ['accent', 'accent-contrast', 'rating', 'playhead'] },
    { key: 'status', tokens: ['success', 'warning', 'danger'] },
    { key: 'waveform', tokens: ['waveform-low', 'waveform-mid', 'waveform-high', 'format-aiff'] },
  ];

  function createFromActive(): void {
    duplicate(active, t('theme-copy-name', { name: label(active) }));
  }

  function doImport(): void {
    if (importTheme(importText)) {
      importText = '';
      toast(t('theme-imported'));
    } else {
      toast(t('theme-import-invalid'), 'error');
    }
  }

  async function copyExport(): Promise<void> {
    await navigator.clipboard.writeText(exportTheme(active));
    toast(t('theme-copied'));
  }
</script>

<AppShell active="settings">
  <div class="page">
    <h1>{t('nav-settings')}</h1>

    <h2>{t('settings-about-title')}</h2>
    <div class="pref">
      <span class="plabel">{t('settings-version', { version: version || '…' })}</span>
      <div class="conf-row">
        {#if upd.status === 'available' && upd.info}
          <span>{t('settings-update-available', { version: upd.info.version })}</span>
          {#if upd.info.can_install}
            <Button kind="primary" onclick={installUpdate}>{t('update-install')}</Button>
          {:else}
            <Button kind="primary" onclick={openReleases}>{t('update-open-page')}</Button>
          {/if}
        {:else if upd.status === 'downloading'}
          <span>{t('update-downloading')} {upd.progress === null ? '' : `${upd.progress}%`}</span>
        {:else if upd.status === 'ready'}
          <span>{t('update-ready')}</span>
          <Button kind="primary" onclick={restartApp}>{t('update-restart')}</Button>
        {:else}
          <Button kind="outline" disabled={upd.status === 'checking'} onclick={() => checkForUpdates(true)}>
            {upd.status === 'checking' ? t('settings-update-checking') : t('settings-update-check')}
          </Button>
        {/if}
      </div>
      <p class="muted">{t('settings-update-hint')}</p>
    </div>
    {#if telemetry.available}
      <div class="pref">
        <label class="check">
          <input type="checkbox" checked={telemetry.consent === 'on'} onchange={(e) => setTelemetry(e.currentTarget.checked)} />
          <span class="plabel">{t('tour-reports')}</span>
        </label>
        <p class="muted">{t('settings-reports-hint')}</p>
      </div>
    {/if}
    {#if usage.available}
      <div class="pref">
        <label class="check">
          <input type="checkbox" checked={usage.consent === 'on'} onchange={(e) => setUsage(e.currentTarget.checked)} />
          <span class="plabel">{t('tour-usage')}</span>
        </label>
        <p class="muted">{t('settings-usage-hint')}</p>
      </div>
    {/if}
    <div class="pref">
      <label class="check">
        <input
          type="checkbox"
          checked={analysis.auto === true}
          onchange={(e) => {
            setAutoAnalyze(e.currentTarget.checked);
            if (e.currentTarget.checked) void startAnalysis(undefined, true);
          }}
        />
        <span class="plabel">{t('settings-analysis-auto')}</span>
      </label>
      <p class="muted">{t('settings-analysis-hint')}</p>
    </div>
    <div class="pref">
      <span class="plabel">{t('settings-tour-title')}</span>
      <p class="muted">{t('settings-tour-hint')}</p>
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
    </div>

    <ExperimentalSettings />

    <h2>{t('settings-bpm-title')}</h2>
    <div class="pref">
      <label for="bpm-conf">{t('settings-bpm-confidence')}</label>
      <div class="conf-row">
        <input
          id="bpm-conf"
          type="range"
          min="50"
          max="100"
          step="1"
          value={Math.round(bpmPref.confidence * 100)}
          oninput={(e) => setBpmConfidence(e.currentTarget.valueAsNumber / 100)}
        />
        <span class="num pct">{Math.round(bpmPref.confidence * 100)}%</span>
        <Button kind="ghost" disabled={bpmPref.confidence === BPM_BATCH_CONFIDENCE} onclick={() => setBpmConfidence(BPM_BATCH_CONFIDENCE)}>
          {t('settings-bpm-reset')}
        </Button>
      </div>
      <p class="muted">{t('settings-bpm-confidence-hint')}</p>
    </div>

    <div class="pref">
      <span class="plabel">{t('settings-bpm-favorites')}</span>
      <p class="muted">{t('settings-bpm-favorites-hint')}</p>
      <div class="favs" role="group" aria-label={t('settings-bpm-favorites')}>
        {#each bpmPref.favorites as b (b)}
          <button class="fav on" aria-label="{t('gar-f-remove')}: {b}" onclick={() => toggleFavoriteBpm(b)}>
            <span class="num">{b}</span><Icon name="x" size={11} />
          </button>
        {:else}
          <span class="muted">{t('settings-bpm-favorites-empty')}</span>
        {/each}
        <input
          class="num favinput"
          inputmode="decimal"
          autocomplete="off"
          placeholder="130"
          aria-label={t('settings-bpm-favorites-add')}
          bind:value={favText}
          onkeydown={(e) => e.key === 'Enter' && addFavorite()}
        />
        <Button kind="ghost" disabled={!favText.trim()} onclick={addFavorite}>{t('settings-bpm-favorites-add')}</Button>
      </div>
      {#if common.filter((c) => !bpmPref.favorites.includes(c.bpm)).length}
        <p class="muted small">{t('settings-bpm-favorites-library')}</p>
        <div class="favs">
          {#each common.filter((c) => !bpmPref.favorites.includes(c.bpm)) as c (c.bpm)}
            <button class="fav" onclick={() => toggleFavoriteBpm(c.bpm)}>
              <span class="num">+ {c.bpm}</span><span class="dim num">{c.tracks}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <h2>{t('theme-title')}</h2>
    <div class="cards">
      {#each allThemes() as th (th.id)}
        <button class="card" class:on={th.id === active.id} onclick={() => setActive(th.id)} aria-pressed={th.id === active.id}>
          <span class="preview" style:background={th.colors.bg} style:border-color={th.colors.border}>
            <i style:background={th.colors['surface-2']}></i>
            <i style:background={th.colors['surface-3']}></i>
            <b style:background={th.colors.accent}></b>
            <u style:background={th.colors['waveform-low']}></u>
            <u style:background={th.colors['waveform-mid']}></u>
          </span>
          <span class="name">{label(th)}</span>
          <span class="kind">{isBuiltin(th.id) ? t('theme-builtin') : t('theme-custom')}</span>
        </button>
      {/each}
    </div>

    <h2>{t('theme-customize')}</h2>
    {#if !custom}
      <p class="muted">{t('theme-customize-hint')}</p>
      <Button kind="outline" icon="plus" onclick={createFromActive}>{t('theme-create')}</Button>
    {:else}
      <div class="editor">
        <div class="bar">
          <label>
            {t('theme-name')}
            <input value={active.name} onchange={(e) => rename(active.id, e.currentTarget.value)} />
          </label>
          <Button kind="ghost" icon="trash" onclick={() => remove(active.id)}>{t('theme-delete')}</Button>
        </div>

        {#if issues.length}
          <p class="warn">
            <Icon name="alert" size={14} />
            {t('theme-contrast-warning')}
            {#each issues as i (i.pair)}
              <span class="num">{t(`theme-pair-${i.pair}`)} {i.ratio.toFixed(1)}:1 (&lt; {i.min})</span>
            {/each}
          </p>
        {/if}

        {#each groups as g (g.key)}
          <section>
            <h3>{t(`theme-group-${g.key}`)}</h3>
            <div class="tokens">
              {#each g.tokens as k (k)}
                <label class="token">
                  <input type="color" value={active.colors[k]} oninput={(e) => setColor(active.id, k, e.currentTarget.value)} />
                  <span>{t(`theme-token-${k}`)}</span>
                  <code>{active.colors[k]}</code>
                </label>
              {/each}
            </div>
          </section>
        {/each}
      </div>
    {/if}

    <h2>{t('theme-share')}</h2>
    <div class="share">
      <div>
        <Button kind="outline" onclick={() => (showExport = !showExport)}>{t('theme-export')}</Button>
        {#if showExport}
          <textarea readonly rows="6" value={exportTheme(active)}></textarea>
          <Button kind="ghost" onclick={copyExport}>{t('theme-copy')}</Button>
        {/if}
      </div>
      <div>
        <textarea rows="4" bind:value={importText} placeholder={t('theme-import-placeholder')}></textarea>
        <Button kind="outline" disabled={!importText.trim()} onclick={doImport}>{t('theme-import')}</Button>
      </div>
    </div>
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px 40px;
    max-width: 900px;
  }
  h1 {
    margin: 0 0 8px;
    font-size: 18px;
  }
  h2 {
    margin: 22px 0 10px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  h3 {
    margin: 14px 0 6px;
    font-size: 11.5px;
    color: var(--text-muted);
  }
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 12px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    background: var(--surface-1);
    border: 2px solid var(--border);
    border-radius: 10px;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .card.on {
    border-color: var(--accent);
  }
  .preview {
    position: relative;
    display: block;
    height: 64px;
    border: 1px solid;
    border-radius: 6px;
    overflow: hidden;
  }
  .preview i {
    position: absolute;
    top: 8px;
    height: 12px;
    width: 40%;
    border-radius: 3px;
  }
  .preview i:nth-of-type(1) {
    left: 8px;
  }
  .preview i:nth-of-type(2) {
    left: 8px;
    top: 26px;
  }
  .preview b {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 28px;
    height: 12px;
    border-radius: 3px;
  }
  .preview u {
    position: absolute;
    bottom: 6px;
    height: 10px;
    border-radius: 2px;
  }
  .preview u:nth-of-type(1) {
    left: 8px;
    width: 40px;
  }
  .preview u:nth-of-type(2) {
    left: 52px;
    width: 24px;
  }
  .name {
    font-size: 13px;
    font-weight: 600;
  }
  .kind {
    font-size: 11px;
    color: var(--text-dim);
  }
  .editor {
    padding: 14px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .bar label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-muted);
  }
  input:not([type]),
  textarea {
    padding: 5px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  textarea {
    display: block;
    width: 100%;
    margin: 8px 0;
    font-family: var(--font-mono);
    font-size: 11px;
    resize: vertical;
  }
  .warn {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin: 12px 0 0;
    font-size: 12px;
    color: var(--warning);
  }
  .tokens {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 8px;
  }
  .token {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .token input {
    width: 28px;
    height: 24px;
    padding: 0;
    background: none;
    border: 1px solid var(--border);
    border-radius: 4px;
    cursor: pointer;
  }
  .token span {
    flex: 1;
  }
  code {
    font: 10.5px var(--font-mono);
    color: var(--text-dim);
  }
  .pref label {
    display: block;
    margin-bottom: 6px;
    font-size: 12.5px;
    font-weight: 600;
  }
  .conf-row {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: 520px;
  }
  .conf-row input {
    flex: 1;
    accent-color: var(--accent);
  }
  .pref label.check {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .pref label.check input {
    accent-color: var(--accent);
  }
  .plabel {
    display: block;
    margin-top: 18px;
    font-size: 12.5px;
    font-weight: 600;
  }
  .favs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 6px 0;
  }
  .fav {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .fav.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .fav .dim {
    color: var(--text-dim);
    font-size: 11px;
  }
  .favinput {
    width: 70px;
    height: 28px;
    padding: 0 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font-size: 12.5px;
  }
  .pct {
    min-width: 40px;
    font-weight: 600;
  }
  .share {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 20px;
  }
</style>
