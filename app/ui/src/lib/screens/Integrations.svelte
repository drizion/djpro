<!-- Integrações (spec §14): todos os softwares aparecem como "Em breve". O Rekordbox (XML) está
     implementado, mas recolhido até o fluxo seguro da spec §14.2. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { open, save } from '@tauri-apps/plugin-dialog';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import PackageCard from './PackageCard.svelte';
  import { t, tError } from '../i18n';
  import {
    ipc,
    isIpcError,
    type IntegrationDto,
    type ManifestExport,
    type ManifestImported,
    type ManifestPreview,
    type RekordboxImport,
    type RekordboxReport,
  } from '../ipc';
  import { exp } from '../stores/export.svelte';
  import { go } from '../stores/router.svelte';
  import { isExperimentalOn, loadExperimental } from '../stores/pendrive.svelte';
  import { toast } from '../stores/toast.svelte';

  let list = $state<IntegrationDto[]>([]);
  const rekordboxAvailable = $derived(list.some((i) => i.id === 'rekordbox' && i.available));
  let pointTo = $state<'library' | 'copies'>('library');
  let busy = $state(false);
  let report = $state<RekordboxReport | null>(null);

  onMount(() => {
    void loadExperimental();
    void ipc.integrationsList().then((l) => (list = l)).catch(() => {});
  });

  let importFile = $state<string | null>(null);
  let overwrite = $state(false);
  let imp = $state<RekordboxImport | null>(null);
  let applied = $state(false);

  async function chooseImport(): Promise<void> {
    const file = await open({ multiple: false, filters: [{ name: 'Rekordbox XML', extensions: ['xml'] }] });
    if (typeof file !== 'string') return;
    importFile = file;
    applied = false;
    await previewImport();
  }

  async function previewImport(): Promise<void> {
    if (!importFile) return;
    try {
      imp = await ipc.rekordboxImportPreview(importFile, overwrite);
    } catch (e) {
      imp = null;
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }

  async function applyImport(): Promise<void> {
    if (!importFile) return;
    busy = true;
    try {
      imp = await ipc.rekordboxImportApply(importFile, overwrite);
      applied = true;
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    } finally {
      busy = false;
    }
  }

  const hasDestination = $derived(exp.destination.trim() !== '');

  async function generate(): Promise<void> {
    const output = await save({
      defaultPath: 'rekordbox.xml',
      filters: [{ name: 'Rekordbox XML', extensions: ['xml'] }],
    });
    if (!output) return;
    busy = true;
    report = null;
    try {
      report = await ipc.rekordboxExport(
        $state.snapshot(exp.config),
        pointTo === 'copies' ? exp.destination : null,
        output,
      );
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    } finally {
      busy = false;
    }
  }

  // ---- Manifesto portátil: leva as análises para outra biblioteca, casando pela assinatura ----
  let mfExported = $state<ManifestExport | null>(null);
  let mfFile = $state<string | null>(null);
  let mfOverwrite = $state(false);
  let mfPreview = $state<ManifestPreview | null>(null);
  let mfDone = $state<ManifestImported | null>(null);

  const fail = (e: unknown): void => toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');

  async function exportManifest(): Promise<void> {
    const output = await save({
      defaultPath: 'analises.djpro-manifest.json',
      filters: [{ name: 'DJPro manifest', extensions: ['json'] }],
    });
    if (!output) return;
    busy = true;
    try {
      mfExported = await ipc.manifestExport(output);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  async function chooseManifest(): Promise<void> {
    const file = await open({ multiple: false, filters: [{ name: 'DJPro manifest', extensions: ['json'] }] });
    if (typeof file !== 'string') return;
    mfFile = file;
    mfDone = null;
    await previewManifest();
  }

  async function previewManifest(): Promise<void> {
    if (!mfFile) return;
    try {
      mfPreview = await ipc.manifestPreview(mfFile, mfOverwrite);
    } catch (e) {
      mfPreview = null;
      fail(e);
    }
  }

  async function applyManifest(): Promise<void> {
    if (!mfFile) return;
    busy = true;
    try {
      mfDone = await ipc.manifestImport(mfFile, mfOverwrite);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  const steps = ['int-rb-step-1', 'int-rb-step-2', 'int-rb-step-3', 'int-rb-step-4'];
</script>

<AppShell active="integrations">
  <div class="page">
    <h1>{t('nav-integrations')}</h1>

    <!-- Rekordbox recolhido ("Em breve") até o novo fluxo seguro (spec §14.2). O código abaixo
         continua pronto: volta a aparecer quando o backend marcar a integração como disponível. -->
    {#if rekordboxAvailable}
    <section class="card main">
      <header>
        <Icon name="plug" size={20} />
        <h2>Rekordbox</h2>
        <span class="ok">{t('int-available')}</span>
      </header>
      <p class="muted">{t('int-rb-explain')}</p>

      <div class="cols">
        <div>
          <h3>{t('int-rb-generate')}</h3>
          <label class="opt">
            <input type="radio" bind:group={pointTo} value="library" />
            <span><strong>{t('int-rb-point-library')}</strong><em>{t('int-rb-point-library-hint')}</em></span>
          </label>
          <label class="opt" class:off={!hasDestination}>
            <input type="radio" bind:group={pointTo} value="copies" disabled={!hasDestination} />
            <span>
              <strong>{t('int-rb-point-copies')}</strong>
              <em>{hasDestination ? exp.destination : t('int-rb-point-copies-none')}</em>
            </span>
          </label>
          <p class="muted small">{t('int-rb-playlists-hint')}</p>
          <Button kind="primary" icon="export" disabled={busy} onclick={generate}>{t('int-rb-button')}</Button>

          {#if report}
            <p class="done">
              <Icon name="check" />
              {t('int-rb-done', { tracks: report.tracks, playlists: report.playlists })}
            </p>
            <code class="path">{report.path}</code>
          {/if}
        </div>

        <div>
          <h3>{t('int-rb-how')}</h3>
          <ol class="steps">
            {#each steps as s (s)}<li>{t(s)}</li>{/each}
          </ol>
        </div>
      </div>
    </section>

    <section class="card main import">
      <header>
        <Icon name="plug" size={20} />
        <h2>{t('int-rb-import-title')}</h2>
      </header>
      <p class="muted">{t('int-rb-import-explain')}</p>
      <div class="row">
        <Button kind="outline" icon="folder" onclick={chooseImport}>{t('int-rb-import-choose')}</Button>
        {#if importFile}<code class="path">{importFile}</code>{/if}
      </div>
      {#if imp}
        <ul class="facts">
          <li><b class="num">{imp.matched}</b> {t('int-rb-import-matched', { total: imp.total })}</li>
          {#if imp.unmatched}<li class="warn"><b class="num">{imp.unmatched}</b> {t('int-rb-import-unmatched')}</li>{/if}
          <li><b class="num">{imp.fields_changed}</b> {t('int-rb-import-fields', { tracks: imp.tracks_changed })}</li>
          <li><b class="num">{imp.cues_new}</b> {t('int-rb-import-cues')}</li>
        </ul>
        {#if imp.unmatched_samples.length}
          <p class="muted small">{t('int-rb-import-unmatched-hint')}</p>
          {#each imp.unmatched_samples as s (s)}<code class="path">{s}</code>{/each}
        {/if}
        <label class="over">
          <input type="checkbox" bind:checked={overwrite} onchange={previewImport} />
          {t('int-rb-import-overwrite')}
        </label>
        {#if applied}
          <p class="done"><Icon name="check" /> {t('int-rb-import-done')} {t('int-rb-import-undo')}</p>
        {:else}
          <Button kind="primary" disabled={busy || (!imp.fields_changed && !imp.cues_new)} onclick={applyImport}>
            {t('int-rb-import-apply')}
          </Button>
        {/if}
      {/if}
    </section>
    {/if}

    <PackageCard />

    <section class="card main import">
      <header>
        <Icon name="export" size={20} />
        <h2>{t('mf-title')}</h2>
      </header>
      <p class="muted">{t('mf-explain')}</p>
      <div class="cols">
        <div>
          <h3>{t('mf-export')}</h3>
          <p class="muted small">{t('mf-export-hint')}</p>
          <p class="muted small warn-text">{t('mf-no-music')}</p>
          <Button kind="outline" icon="export" disabled={busy} onclick={exportManifest}>{t('mf-export-button')}</Button>
          {#if mfExported}
            <p class="done">
              <Icon name="check" />
              {t('mf-export-done', { count: mfExported.exported })}
            </p>
            {#if mfExported.without_signature}
              <p class="muted small warn-text">{t('mf-export-nosig', { count: mfExported.without_signature })}</p>
            {/if}
          {/if}
        </div>
        <div>
          <h3>{t('mf-import')}</h3>
          <p class="muted small">{t('mf-import-hint')}</p>
          <Button kind="outline" icon="folder" onclick={chooseManifest}>{t('mf-import-choose')}</Button>
          {#if mfFile}<code class="path">{mfFile}</code>{/if}
          {#if mfPreview}
            <ul class="facts">
              <li>
                <b class="num">{mfPreview.by_audio + mfPreview.by_file + mfPreview.by_fingerprint}</b>
                {t('mf-matched', { total: mfPreview.entries })}
              </li>
              <li class="sub">
                {t('mf-matched-by', {
                  audio: mfPreview.by_audio,
                  file: mfPreview.by_file,
                  fingerprint: mfPreview.by_fingerprint,
                })}
              </li>
              {#if mfPreview.unmatched}<li class="warn"><b class="num">{mfPreview.unmatched}</b> {t('mf-unmatched')}</li>{/if}
              <li>
                <b class="num">{mfPreview.changes.fields}</b>
                {t('mf-fields', { tracks: mfPreview.changes.tracks_changed })}
              </li>
              <li><b class="num">{mfPreview.changes.cues}</b> {t('mf-cues')}</li>
              <li><b class="num">{mfPreview.changes.beatgrids}</b> {t('mf-beatgrids')}</li>
            </ul>
            {#if mfPreview.signature_missing}
              <p class="muted small warn-text">{t('mf-signature-missing', { count: mfPreview.signature_missing })}</p>
            {/if}
            <label class="over">
              <input type="checkbox" bind:checked={mfOverwrite} onchange={previewManifest} />
              {t('mf-overwrite')}
            </label>
            {#if mfDone}
              <p class="done"><Icon name="check" /> {t('mf-done')} {t('int-rb-import-undo')}</p>
            {:else}
              <Button
                kind="primary"
                disabled={busy || !(mfPreview.changes.fields || mfPreview.changes.cues || mfPreview.changes.beatgrids || mfPreview.changes.suggestions)}
                onclick={applyManifest}
              >{t('mf-apply')}</Button>
            {/if}
          {/if}
        </div>
      </div>
    </section>

    {#if isExperimentalOn('pendrive')}
      <section class="card main import">
        <header>
          <Icon name="export" size={20} />
          <h2>{t('pd-card-title')}</h2>
          <span class="exp-badge">{t('exp-badge')}</span>
        </header>
        <p class="muted">{t('pd-card-text')}</p>
        <Button kind="outline" onclick={() => go('pendrive')}>{t('pd-card-open')}</Button>
      </section>
    {/if}

    {#if isExperimentalOn('device_library')}
      <section class="card main import">
        <header>
          <Icon name="export" size={20} />
          <h2>{t('di-card-title')}</h2>
          <span class="exp-badge">{t('exp-badge')}</span>
        </header>
        <p class="muted">{t('di-card-text')}</p>
        <Button kind="outline" onclick={() => go('device-import')}>{t('pd-card-open')}</Button>
      </section>
    {/if}

    <div class="soon">
      {#each list.filter((i) => !i.available) as i (i.id)}
        <section class="card dim">
          <header><Icon name="plug" size={16} /><h2>{i.name}</h2></header>
          <span class="muted">{t('soon')}</span>
        </section>
      {/each}
    </div>
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px;
    max-width: 980px;
  }
  h1 {
    margin: 0 0 16px;
    font-size: 18px;
  }
  .card {
    padding: 16px 20px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .card header {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--accent);
  }
  h2 {
    margin: 0;
    font-size: 15px;
    color: var(--text);
  }
  h3 {
    margin: 0 0 10px;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .ok {
    padding: 1px 8px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success);
    font-size: 11px;
    font-weight: 600;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .small {
    font-size: 11.5px;
    margin: 8px 0 14px;
  }
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 28px;
    margin-top: 14px;
  }
  .opt {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-bottom: 8px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    font-size: 12.5px;
    cursor: pointer;
  }
  .opt.off {
    opacity: 0.5;
    cursor: default;
  }
  .opt input {
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .opt span {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .opt em {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-style: normal;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .steps {
    margin: 0;
    padding-left: 18px;
    font-size: 12.5px;
    line-height: 1.7;
    color: var(--text-muted);
  }
  .done {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 14px 0 4px;
    color: var(--success);
    font-size: 12.5px;
  }
  .path {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font: 11.5px var(--font-mono);
    color: var(--text-muted);
  }
  .import {
    margin-top: 16px;
  }
  .facts {
    margin: 14px 0 8px;
    padding: 0;
    list-style: none;
    font-size: 12.5px;
    line-height: 1.8;
  }
  .facts .warn {
    color: var(--warning);
  }
  .facts b {
    margin-right: 4px;
  }
  .facts .sub {
    margin: -4px 0 4px 2px;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .warn-text {
    color: var(--warning);
  }
  .over {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 0 12px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .over input {
    accent-color: var(--accent);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 12px;
  }
  .soon {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 12px;
    margin-top: 16px;
  }
  .dim {
    opacity: 0.6;
  }
  .exp-badge {
    padding: 1px 8px;
    border: 1px solid color-mix(in srgb, var(--warning) 50%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--warning) 14%, transparent);
    color: var(--warning);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.6px;
    text-transform: uppercase;
  }
</style>
