<!-- Extrair metadados do nome do arquivo (spec §10.4): padrão automático ou montado com campos,
     prévia antes → depois e aplicação como uma única ação desfazível. -->
<script lang="ts">
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import { t } from '../../i18n';
  import { ipc, isIpcError, type PreviewRow } from '../../ipc';
  import { extractFromFilename, lib } from '../../stores/library.svelte';

  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  const FIELDS = ['artist', 'title', 'version', 'bpm', 'key'] as const;
  const TOKENS = [...FIELDS, 'track'] as const;

  /** Vazio = detectar o padrão de cada arquivo sozinho. */
  let pattern = $state('');
  let overwrite = $state(false);
  let chosen = $state<Record<string, boolean>>({ artist: true, title: true, version: true, bpm: true, key: true });
  let rows = $state<PreviewRow[]>([]);
  let invalid = $state(false);
  let input = $state<HTMLInputElement>();

  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const p = pattern;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        rows = await ipc.filenamePreview(ids, p.trim() || null);
        invalid = false;
      } catch (e) {
        invalid = isIpcError(e) && e.code === 'invalid-pattern';
        if (!invalid) throw e;
      }
    }, 150);
    return () => clearTimeout(timer);
  });

  const current = (id: number, f: string): string | null => {
    const r = lib.selected[id];
    if (!r) return null;
    const v = f === 'key' ? r.key : f === 'bpm' ? (r.bpm?.toFixed(2) ?? null) : (r as Record<string, unknown>)[f];
    return v == null || v === '' ? null : String(v);
  };

  /** Valor que será gravado, ou `null` se o campo não muda. */
  function after(row: PreviewRow, f: string): string | null {
    const found = row.fields.find((x) => x.field === f)?.value;
    if (!found || !chosen[f]) return null;
    return overwrite || current(row.id, f) === null ? found : null;
  }

  const matched = $derived(rows.filter((r) => r.pattern));
  const changes = $derived(rows.filter((r) => FIELDS.some((f) => after(r, f) !== null)));

  function insert(token: string): void {
    const el = input;
    const text = `{${token}}`;
    const [a, b] = el ? [el.selectionStart ?? pattern.length, el.selectionEnd ?? pattern.length] : [pattern.length, pattern.length];
    pattern = pattern.slice(0, a) + text + pattern.slice(b);
    el?.focus();
  }

  async function apply(): Promise<void> {
    const fields = FIELDS.filter((f) => chosen[f]);
    await extractFromFilename(ids, pattern.trim() || null, fields, overwrite);
    onclose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<div class="backdrop" role="presentation" onclick={onclose}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('filename-title')} onclick={(e) => e.stopPropagation()} onkeydown={() => {}} tabindex="-1">
    <header>
      <Icon name="file" size={18} />
      <h2>{t('filename-title')}</h2>
      <button class="close" aria-label={t('history-close')} onclick={onclose}><Icon name="x" /></button>
    </header>

    <label class="pattern">
      <span>{t('filename-pattern')}</span>
      <input
        bind:this={input}
        bind:value={pattern}
        class:bad={invalid}
        placeholder={t('filename-auto')}
        spellcheck="false"
      />
      {#if invalid}<em class="err">{t('erro-invalid-pattern')}</em>{/if}
    </label>
    <div class="tokens">
      {#each TOKENS as tk (tk)}
        <button onclick={() => insert(tk)}>{tk === 'track' ? t('filename-track') : t(`field-${tk}`)}</button>
      {/each}
    </div>

    <div class="options">
      {#each FIELDS as f (f)}
        <label><input type="checkbox" bind:checked={chosen[f]} /> {t(`field-${f}`)}</label>
      {/each}
      <label class="over"><input type="checkbox" bind:checked={overwrite} /> {t('filename-overwrite')}</label>
    </div>

    <div class="table">
      <div class="head"><span>{t('filename-col-file')}</span><span>{t('filename-col-before')}</span><span>{t('filename-col-after')}</span></div>
      <div class="body">
        {#each rows as r (r.id)}
          <div class="row" class:nomatch={!r.pattern}>
            <span class="file" title={r.file_name}>{r.file_name}</span>
            <span class="before">
              {#each FIELDS as f (f)}
                {@const c = current(r.id, f)}
                {#if c && r.fields.some((x) => x.field === f)}<span><b>{t(`field-${f}`)}</b> {c}</span>{/if}
              {/each}
            </span>
            <span class="after">
              {#if !r.pattern}
                <em>{t('filename-nomatch')}</em>
              {:else}
                {#each FIELDS as f (f)}
                  {@const a = after(r, f)}
                  {#if a !== null}<span><b>{t(`field-${f}`)}</b> {a}</span>{/if}
                {/each}
              {/if}
            </span>
          </div>
        {/each}
      </div>
    </div>

    <footer>
      <span class="sum">{t('filename-summary', { changes: changes.length, matched: matched.length, total: rows.length })}</span>
      <Button kind="ghost" onclick={onclose}>{t('filename-cancel')}</Button>
      <Button kind="primary" disabled={!changes.length || invalid} onclick={apply}>{t('filename-apply', { count: changes.length })}</Button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.6);
    z-index: 40;
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 880px;
    max-width: 94vw;
    max-height: 84vh;
    padding: 20px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.6);
    outline: none;
  }
  header {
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
  .close {
    margin-left: auto;
    display: flex;
    background: none;
    border: 0;
    color: var(--text-muted);
    cursor: pointer;
  }
  .pattern {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .pattern > span {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .pattern input {
    height: 32px;
    padding: 0 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: 12.5px var(--font-mono);
  }
  .pattern input:focus {
    outline: none;
    border-color: var(--accent);
  }
  .pattern input.bad {
    border-color: var(--danger);
  }
  .err {
    font-style: normal;
    font-size: 11.5px;
    color: var(--danger);
  }
  .tokens {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tokens button {
    padding: 3px 10px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 11.5px;
    cursor: pointer;
  }
  .tokens button:hover {
    color: var(--accent);
    border-color: var(--accent);
  }
  .options {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .options label {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .options input {
    accent-color: var(--accent);
  }
  .over {
    margin-left: auto;
  }
  .table {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: 1.1fr 1fr 1.2fr;
    gap: 12px;
    padding: 6px 10px;
  }
  .head {
    background: var(--surface-2);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .body {
    overflow-y: auto;
    min-height: 120px;
  }
  .row {
    font-size: 12px;
    border-top: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  }
  .row.nomatch {
    background: color-mix(in srgb, var(--warning) 10%, transparent);
  }
  .file {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-family: var(--font-mono);
    font-size: 11.5px;
  }
  .before,
  .after {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .before {
    color: var(--text-muted);
  }
  .after {
    color: var(--success);
  }
  .after em {
    font-style: normal;
    color: var(--warning);
  }
  b {
    margin-right: 4px;
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .sum {
    margin-right: auto;
    color: var(--text-muted);
    font-size: 12px;
  }
</style>
