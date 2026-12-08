<!-- Ajustes › Aparência: temas, editor de paleta própria com aviso de contraste, compartilhar
     como texto e uma prévia ao vivo com as cores do tema em edição (spec §15.2). -->
<script lang="ts">
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import Card from './Card.svelte';
  import { t } from '../../i18n';
  import type { Theme, ThemeColors } from '../../themes';
  import { toast } from '../../stores/toast.svelte';
  import {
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
  } from '../../stores/theme.svelte';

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

  /** A prévia redefine as variáveis do tema só dentro dela, com as cores do tema em edição. */
  const previewVars = $derived(
    Object.entries(active.colors)
      .map(([k, v]) => `--${k}:${v}`)
      .join(';'),
  );

  /** Faixas de exemplo da prévia (só ilustram o tema). */
  const sample = [
    { title: 'Losing It', artist: 'Fisher', genre: 'Tech House', bpm: '125.00', on: true },
    { title: 'Jealous', artist: 'Mochakk', genre: 'Tech House', bpm: '125.00', on: false },
    { title: 'Hypnotized', artist: 'Purple Disco Machine', genre: 'House', bpm: '124.00', on: false },
    { title: 'Afraid', artist: 'Black Coffee', genre: 'Afro House', bpm: '122.00', on: false },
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

<div class="grid">
  <div class="col">
    <div>
      <h2 class="sub">{t('theme-title')}</h2>
      <div class="cards">
        {#each allThemes() as th (th.id)}
          <button class="th" class:on={th.id === active.id} onclick={() => setActive(th.id)} aria-pressed={th.id === active.id}>
            <span class="preview" style:background={th.colors.bg} style:border-color={th.colors.border}>
              <i style:background={th.colors['surface-3']}></i>
              <i style:background={th.colors['surface-3']}></i>
              <u style:background={th.colors['waveform-mid']}></u>
              <b style:background={th.colors.accent}></b>
            </span>
            <span class="meta">
              <span class="name">{label(th)}</span>
              <span class="kind" class:mine={!isBuiltin(th.id)}>{isBuiltin(th.id) ? t('theme-builtin') : t('theme-custom')}</span>
            </span>
          </button>
        {/each}
      </div>
    </div>

    <Card title={t('theme-customize')} hint={custom ? undefined : t('theme-customize-hint')}>
      {#if !custom}
        <Button kind="outline" icon="plus" onclick={createFromActive}>{t('theme-create')}</Button>
      {:else}
        <div class="bar">
          <label>
            {t('theme-name')}
            <input value={active.name} onchange={(e) => rename(active.id, e.currentTarget.value)} />
          </label>
          <Button kind="ghost" icon="trash" onclick={() => remove(active.id)}>{t('theme-delete')}</Button>
        </div>

        <div class="chips">
          {#if issues.length}
            {#each issues as i (i.pair)}
              <span class="chip warn"><Icon name="alert" size={13} /> {t(`theme-pair-${i.pair}`)} <span class="num">{i.ratio.toFixed(1)}:1 (&lt; {i.min})</span></span>
            {/each}
          {:else}
            <span class="chip ok"><Icon name="check" size={13} /> {t('theme-contrast-ok')}</span>
          {/if}
        </div>

        {#each groups as g (g.key)}
          <div class="grp">
            <span class="glabel">{t(`theme-group-${g.key}`)}</span>
            <div class="tokens">
              {#each g.tokens as k (k)}
                <label class="token">
                  <input type="color" value={active.colors[k]} oninput={(e) => setColor(active.id, k, e.currentTarget.value)} />
                  <span class="tname">{t(`theme-token-${k}`)}</span>
                  <code>{active.colors[k]}</code>
                </label>
              {/each}
            </div>
          </div>
        {/each}
      {/if}

      <div class="share">
        <Button kind="outline" onclick={() => (showExport = !showExport)}>{t('theme-export')}</Button>
        <Button kind="outline" disabled={!importText.trim()} onclick={doImport}>{t('theme-import')}</Button>
      </div>
      {#if showExport}
        <textarea readonly rows="5" value={exportTheme(active)} aria-label={t('theme-export')}></textarea>
        <Button kind="ghost" onclick={copyExport}>{t('theme-copy')}</Button>
      {/if}
      <textarea rows="3" bind:value={importText} placeholder={t('theme-import-placeholder')} aria-label={t('theme-import')}></textarea>
    </Card>
  </div>

  <aside>
    <h2 class="sub">{t('theme-preview-title')}</h2>
    <div class="pv" style={previewVars}>
      <div class="pv-top">
        <i class="dot"></i><b>{t('app-name')}</b>
        <span class="tabs"><b>{t('nav-library')}</b><span>{t('nav-garimpo')}</span></span>
      </div>
      <div class="wave"><span class="bars"></span><span class="head"></span></div>
      <div class="rows">
        {#each sample as s (s.title)}
          <div class="trow" class:on={s.on}>
            <b>{s.title}</b><span class="mu">{s.artist}</span><span>● {s.genre}</span><span class="num r">{s.bpm}</span>
          </div>
        {/each}
      </div>
      <div class="pv-card">
        <div class="stars" aria-hidden="true">★★★★☆</div>
        <span class="pbtn">✦ {t('theme-preview-suggest')}</span>
        <span class="pbtn next">{t('theme-preview-next')}</span>
      </div>
      <p class="note">{t('theme-preview-note')}</p>
    </div>
  </aside>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(300px, 420px);
    gap: 28px;
    align-items: start;
  }
  @media (max-width: 1150px) {
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .sub {
    margin: 0 0 12px;
    font-size: 15px;
    font-weight: 600;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 12px;
  }
  .th {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .th.on {
    padding: 9px;
    border: 2px solid var(--accent);
  }
  .preview {
    position: relative;
    display: block;
    height: 76px;
    border: 1px solid;
    border-radius: 6px;
    overflow: hidden;
  }
  .preview i {
    position: absolute;
    left: 8px;
    width: 30px;
    height: 5px;
    border-radius: 2px;
  }
  .preview i:nth-of-type(1) {
    top: 10px;
  }
  .preview i:nth-of-type(2) {
    top: 20px;
  }
  .preview u {
    position: absolute;
    left: 46px;
    right: 8px;
    top: 10px;
    height: 30px;
    border-radius: 2px;
    opacity: 0.85;
  }
  .preview b {
    position: absolute;
    right: 8px;
    bottom: 8px;
    width: 28px;
    height: 8px;
    border-radius: 2px;
  }
  .meta {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
  }
  .name {
    font-size: 13px;
  }
  .kind {
    color: var(--text-dim);
    font-size: 11px;
  }
  .kind.mine {
    color: var(--accent);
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
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 14px 0 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 6px;
    font-size: 12px;
  }
  .chip.ok {
    color: var(--success);
    background: color-mix(in srgb, var(--success) 15%, transparent);
    border: 1px solid color-mix(in srgb, var(--success) 40%, transparent);
  }
  .chip.warn {
    color: var(--warning);
    background: color-mix(in srgb, var(--warning) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--warning) 40%, transparent);
  }
  .grp {
    display: grid;
    grid-template-columns: 130px 1fr;
    gap: 12px;
    padding: 12px 0;
    border-top: 1px solid var(--border);
  }
  .grp:first-of-type {
    margin-top: 10px;
  }
  .glabel {
    padding-top: 4px;
    color: var(--text-muted);
    font-size: 12px;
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
  .tname {
    flex: 1;
  }
  code {
    font: 10.5px var(--font-mono);
    color: var(--text-dim);
  }
  .share {
    display: flex;
    gap: 10px;
    margin-top: 12px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }

  /* Prévia ao vivo: variáveis redefinidas inline com as cores do tema em edição. */
  .pv {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    color: var(--text);
    font-size: 12.5px;
  }
  .pv-top {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--accent);
  }
  .tabs {
    display: inline-flex;
    margin-left: 10px;
    padding: 3px;
    background: var(--bg);
    border-radius: 6px;
  }
  .tabs b,
  .tabs span {
    padding: 4px 12px;
    border-radius: 4px;
    font-weight: 600;
  }
  .tabs b {
    background: var(--surface-3);
  }
  .tabs span {
    color: var(--text-dim);
  }
  .wave {
    position: relative;
    height: 84px;
    overflow: hidden;
    background: var(--bg);
    border-radius: 8px;
  }
  .bars {
    position: absolute;
    inset: 12px 10px;
    background: linear-gradient(to bottom, var(--waveform-high) 0 22%, var(--waveform-mid) 22% 62%, var(--waveform-low) 62%);
    mask: repeating-linear-gradient(90deg, #000 0 2px, transparent 2px 4px);
  }
  .head {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 38%;
    width: 2px;
    background: var(--playhead);
  }
  .trow {
    display: grid;
    grid-template-columns: 1.1fr 1.2fr 1fr 56px;
    gap: 8px;
    align-items: center;
    height: 32px;
    padding: 0 10px;
    white-space: nowrap;
    overflow: hidden;
  }
  .trow > * {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .trow b {
    font-weight: 600;
  }
  .trow.on {
    background: color-mix(in srgb, var(--accent) 15%, transparent);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .trow.on b {
    color: var(--accent);
  }
  .mu {
    color: var(--text-muted);
  }
  .r {
    text-align: right;
  }
  .pv-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 14px;
    background: var(--bg);
    border-radius: 10px;
  }
  .stars {
    color: var(--rating);
    letter-spacing: 2px;
  }
  .pbtn {
    display: inline-flex;
    align-items: center;
    height: 30px;
    padding: 0 14px;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .pbtn.next {
    align-self: flex-end;
    padding: 0 22px;
  }
  .note {
    margin: 0;
    color: var(--text-dim);
    font-size: 11.5px;
  }
</style>
