<!-- Inspetor (spec §10.1, §10.3): edita uma faixa ou várias. Em lote, campos com valores diferentes
     aparecem como ‹vários›; só o campo alterado é gravado, em todas as selecionadas. -->
<script lang="ts">
  import Stars from '../Stars.svelte';
  import Icon from '../ui/Icon.svelte';
  import { t } from '../../i18n';
  import type { Field, TrackRow } from '../../ipc';
  import { applyEdits, lib, selectedRows } from '../../stores/library.svelte';

  let { onhistory }: { onhistory: (row: TrackRow) => void } = $props();

  const rows = $derived(Object.keys(lib.selected).length ? selectedRows() : []);
  const single = $derived(rows.length === 1 ? rows[0] : undefined);

  /** Valor comum do campo nas selecionadas, ou `undefined` se forem diferentes. */
  function common(f: Field): string | undefined {
    const values = new Set(rows.map((r) => valueOf(r, f)));
    return values.size === 1 ? [...values][0] : undefined;
  }

  function valueOf(r: TrackRow, f: Field): string {
    const v = f === 'key' ? r.key : f === 'bpm' ? (r.bpm != null ? r.bpm.toFixed(2) : null) : r[f];
    return v == null ? '' : String(v);
  }

  async function commit(f: Field, el: HTMLInputElement): Promise<void> {
    const before = common(f);
    const value = el.value;
    // Em lote, campo vazio que já mostrava ‹vários› não deve apagar nada.
    if (before === undefined && value === '') return;
    if (before === value) return;
    await applyEdits([{ field: f, value: value === '' ? null : value }]);
  }

  function onkey(e: KeyboardEvent): void {
    const el = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') el.blur();
    if (e.key === 'Escape') {
      el.value = el.defaultValue;
      el.blur();
    }
  }

  const textFields: { f: Field; mono?: boolean; half?: boolean }[] = [
    { f: 'title' },
    { f: 'artist' },
    { f: 'version' },
    { f: 'album' },
  ];
  const ratingCommon = $derived(rows.length ? common('rating') : undefined);
</script>

<aside class="inspector">
  {#if !rows.length}
    <p class="empty">{t('inspector-empty')}</p>
  {:else}
    <header>
      {#if !single}<span class="badge">{t('inspector-batch')}</span>{/if}
      <h2>{single ? (single.title ?? single.rel_path.split('/').pop()) : t('inspector-tracks', { count: rows.length })}</h2>
      {#if single?.artist}<p class="muted">{single.artist}</p>{/if}
    </header>

    {#key rows.map((r) => `${r.id}:${valueOf(r, 'title')}${valueOf(r, 'genre')}${valueOf(r, 'bpm')}${r.rating}`).join()}
      {#each textFields as { f } (f)}
        {@const v = common(f)}
        <label>
          <span>{t(`field-${f}`)}</span>
          <input
            value={v ?? ''}
            placeholder={v === undefined ? t('inspector-various') : ''}
            onkeydown={onkey}
            onblur={(e) => commit(f, e.currentTarget)}
          />
        </label>
      {/each}

      <label>
        <span>{t('field-genre')}</span>
        <input
          list="genre-options"
          value={common('genre') ?? ''}
          placeholder={common('genre') === undefined ? t('inspector-various') : ''}
          onkeydown={onkey}
          onblur={(e) => commit('genre', e.currentTarget)}
        />
        <datalist id="genre-options">
          {#each lib.genres as g (g.id)}<option value={g.name}></option>{/each}
        </datalist>
      </label>

      <div class="pair">
        {#each ['bpm', 'key', 'year'] as const as f (f)}
          {@const v = common(f)}
          <label>
            <span>{t(`field-${f}`)}</span>
            <input
              class="num"
              value={v ?? ''}
              placeholder={v === undefined ? t('inspector-various') : ''}
              inputmode={f === 'key' ? 'text' : 'decimal'}
              onkeydown={onkey}
              onblur={(e) => commit(f, e.currentTarget)}
            />
          </label>
        {/each}
      </div>

      <div class="rating">
        <span>{t('field-rating')}</span>
        <Stars
          size={20}
          value={Number(ratingCommon ?? 0)}
          various={ratingCommon === undefined}
          onchange={(n) => applyEdits([{ field: 'rating', value: String(n) }])}
        />
        {#if ratingCommon === undefined}<em class="muted">{t('inspector-various')}</em>{/if}
      </div>

      <label>
        <span>{t('field-comment')}</span>
        <input
          value={common('comment') ?? ''}
          placeholder={common('comment') === undefined ? t('inspector-various') : ''}
          onkeydown={onkey}
          onblur={(e) => commit('comment', e.currentTarget)}
        />
      </label>
    {/key}

    {#if single}
      <div class="file">
        <span>{t('inspector-file')}</span>
        <code>{single.rel_path}</code>
        {#if single.dirty}<p class="dirty"><i></i>{t('inspector-not-written')}</p>{/if}
        <button class="link" onclick={() => onhistory(single)}>
          <Icon name="history" /> {t('inspector-history')}
        </button>
      </div>
    {/if}
  {/if}
</aside>

<style>
  .inspector {
    height: 100%;
    overflow-y: auto;
    padding: 16px;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
  }
  .empty {
    margin-top: 40%;
    text-align: center;
    color: var(--text-dim);
  }
  header {
    margin-bottom: 12px;
  }
  .badge {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--accent);
  }
  h2 {
    margin: 4px 0 2px;
    font-size: 16px;
    overflow-wrap: anywhere;
  }
  .muted {
    margin: 0;
    color: var(--text-muted);
  }
  label,
  .rating,
  .file {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin-bottom: 12px;
  }
  label > span,
  .rating > span,
  .file > span {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  input {
    min-width: 0;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    user-select: text;
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
  input::placeholder {
    color: var(--text-dim);
  }
  input.num {
    font-family: var(--font-mono);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .rating em {
    font-size: 11px;
    font-style: normal;
  }
  code {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .dirty {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 0 0;
    font-size: 11.5px;
    color: var(--warning);
  }
  .dirty i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warning);
  }
  .link {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 12px;
  }
  .link:hover {
    color: var(--accent);
  }
</style>
