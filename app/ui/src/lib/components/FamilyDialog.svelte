<!-- Agrupar gêneros numa família (spec §11.2.4): "Funk Bruxaria", "Funk Berimbau"... viram estilos
     de "Funk". Nada é renomeado nem apagado; é uma ação do histórico (Ctrl+Z desfaz). -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from './ui/Button.svelte';
  import Icon from './ui/Icon.svelte';
  import { fmt, t } from '../i18n';
  import { ipc, type GenreCount, type ModelStatus } from '../ipc';
  import { shortStyleName, topLevel, type FamilySuggestion } from '../genres';
  import { fam, groupFamily, setShort } from '../stores/families.svelte';
  import { lib } from '../stores/library.svelte';

  let { suggestion, onclose, ondone }: { suggestion: FamilySuggestion; onclose: () => void; ondone?: () => void } = $props();

  // O diálogo nasce para uma sugestão e some com ela: o valor inicial é o que interessa.
  /* svelte-ignore state_referenced_locally */
  let styles = $state<GenreCount[]>([...suggestion.styles]);
  /* svelte-ignore state_referenced_locally */
  let merge = $state<number[]>(suggestion.duplicates.map((g) => g.id));
  let status = $state<ModelStatus | null>(null);
  let busy = $state(false);

  onMount(() => {
    void ipc.genreModelStatus().then((s) => (status = s)).catch(() => {});
  });

  const checked = $state<Record<number, boolean>>({});
  const on = (id: number): boolean => checked[id] ?? true;

  const chosen = $derived(styles.filter((g) => on(g.id)));
  const confirmedOf = (id: number): number => status?.genres.find((g) => g.id === id)?.confirmed ?? 0;
  const min = $derived(status?.min_per_genre ?? 3);

  /** Gêneros soltos que não estão na lista, para somar à família (ex.: "Favela Bass"). */
  const others = $derived(
    topLevel(lib.genres).filter(
      (g) => g.id !== suggestion.existing?.id && !styles.some((s) => s.id === g.id) && !suggestion.duplicates.some((d) => d.id === g.id) && !lib.genres.some((x) => x.parent === g.id),
    ),
  );

  function addOther(e: Event): void {
    const select = e.currentTarget as HTMLSelectElement;
    const g = lib.genres.find((x) => x.id === Number(select.value));
    select.value = '';
    if (g) styles = [...styles, g];
  }

  async function confirm(): Promise<void> {
    busy = true;
    const ok = await groupFamily(
      suggestion,
      chosen.map((g) => g.id),
      merge,
    );
    busy = false;
    if (ok) {
      ondone?.();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<div class="backdrop" role="presentation" onclick={onclose}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('fam-dialog-title')} onclick={(e) => e.stopPropagation()} onkeydown={() => {}} tabindex="-1">
    <header>
      <Icon name="sparkle" size={18} />
      <h2>{t('fam-dialog-title')}</h2>
      <span class="sub">{t('fam-dialog-sub')}</span>
      <button class="close" aria-label={t('history-close')} onclick={onclose}><Icon name="x" /></button>
    </header>

    <div class="grid">
      <section class="left">
        <h3>{t('fam-dialog-enter', { name: suggestion.name })}</h3>
        {#each styles as g (g.id)}
          <label class="row">
            <input type="checkbox" checked={on(g.id)} onchange={(e) => (checked[g.id] = e.currentTarget.checked)} />
            <i style:background={g.color}></i>
            <span class="name">{g.name}</span>
            <span class="num cnt">{confirmedOf(g.id) ? t('fam-dialog-confirmed', { count: confirmedOf(g.id) }) : t('fam-dialog-tracks', { count: g.tracks })}</span>
          </label>
        {/each}
        {#each suggestion.duplicates as g (g.id)}
          <label class="row">
            <input type="checkbox" checked={merge.includes(g.id)} onchange={(e) => (merge = e.currentTarget.checked ? [...merge, g.id] : merge.filter((x) => x !== g.id))} />
            <i style:background={g.color}></i>
            <span class="name">“{g.name}” <span class="dim">{t('fam-dialog-duplicate')}</span></span>
            <span class="tag">{t('fam-dialog-merge', { name: suggestion.name })}</span>
          </label>
        {/each}
        {#if others.length}
          <div class="more">
            <select aria-label={t('fam-dialog-add')} onchange={addOther}>
              <option value="">{t('fam-dialog-add')}</option>
              {#each others as g (g.id)}<option value={String(g.id)}>{g.name}</option>{/each}
            </select>
          </div>
        {/if}
      </section>

      <section class="right">
        <h3>{t('fam-dialog-preview')}</h3>
        <div class="preview">
          <div class="fhead">
            <i style:background={suggestion.existing?.color ?? 'var(--success)'}></i>
            <b>{suggestion.name}</b>
            <span class="tag">{suggestion.existing ? t('fam-dialog-family-tag', { count: chosen.length }) : t('fam-dialog-new-tag', { count: chosen.length })}</span>
          </div>
          <ul>
            {#each chosen as g (g.id)}
              {@const n = confirmedOf(g.id)}
              <li>
                <i style:background={g.color}></i>
                <span class="name">{fam.short ? shortStyleName(g.name, suggestion.name) : g.name}</span>
                {#if status}
                  <span class="tag" class:ok={n >= min}>{n >= min ? t('fam-dialog-can-suggest') : t('fam-dialog-missing', { count: min - n })}</span>
                {/if}
              </li>
            {/each}
          </ul>
        </div>

        <label class="short">
          <input type="checkbox" checked={fam.short} onchange={(e) => setShort(e.currentTarget.checked)} />
          <span><b>{t('fam-dialog-short')}</b><br /><span class="dim">{t('fam-dialog-short-hint', { name: suggestion.name })}</span></span>
        </label>

        <div class="what">
          <h3>{t('fam-dialog-train')}</h3>
          <p><Icon name="check" size={13} stroke={2.5} />{t('fam-dialog-train-1', { name: suggestion.name })}</p>
          <p><Icon name="check" size={13} stroke={2.5} />{t('fam-dialog-train-2', { name: suggestion.name })}</p>
          <p><Icon name="check" size={13} stroke={2.5} />{t('fam-dialog-train-3')}</p>
        </div>
      </section>
    </div>

    <footer>
      <span class="dim">{t('fam-dialog-more')}</span>
      <Button kind="ghost" onclick={onclose}>{t('genres-cancel')}</Button>
      <Button kind="primary" disabled={busy || chosen.length === 0} onclick={confirm}>{t('fam-dialog-confirm', { count: fmt.number(chosen.length + merge.length), name: suggestion.name })}</Button>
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
    width: 880px;
    max-width: 94vw;
    max-height: 88vh;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.6);
    outline: none;
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 12px;
    padding: 16px 22px;
    border-bottom: 1px solid var(--border);
    color: var(--accent);
  }
  header :global(svg) {
    align-self: center;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    color: var(--text);
  }
  h3 {
    margin: 0 0 6px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .sub,
  .dim {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .close {
    margin-left: auto;
    align-self: center;
    display: flex;
    background: none;
    border: 0;
    color: var(--text-muted);
    cursor: pointer;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    min-height: 0;
    overflow-y: auto;
  }
  .left,
  .right {
    padding: 18px 22px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .left {
    border-right: 1px solid var(--border);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 0;
    font-size: 13.5px;
    cursor: pointer;
  }
  input[type='checkbox'] {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
    margin: 0;
    flex: none;
  }
  i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .name {
    flex: 1;
    min-width: 0;
  }
  .cnt {
    color: var(--text-dim);
    font-size: 12px;
  }
  .tag {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--surface-3);
    color: var(--text-muted);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }
  .tag.ok {
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success);
  }
  .more {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px dashed var(--border);
  }
  select {
    height: 30px;
    padding: 0 8px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .preview {
    padding: 12px 14px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .fhead {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 15px;
  }
  .fhead i {
    width: 10px;
    height: 10px;
  }
  ul {
    margin: 8px 0 0 4px;
    padding: 0 0 0 16px;
    list-style: none;
    border-left: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13.5px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .short {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    margin-top: 10px;
    font-size: 13.5px;
    line-height: 1.4;
  }
  .short input {
    margin-top: 2px;
  }
  .what {
    margin-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .what p {
    display: flex;
    gap: 10px;
    margin: 0;
    font-size: 13px;
    line-height: 1.4;
  }
  .what p :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--success);
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    padding: 14px 22px;
    border-top: 1px solid var(--border);
  }
  footer .dim {
    margin-right: auto;
  }
</style>
