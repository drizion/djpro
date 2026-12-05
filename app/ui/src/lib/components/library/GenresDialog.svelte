<!-- Gerenciador de gêneros (spec §11): criar, renomear, cor, favorito, mesclar e excluir.
     Cada operação é uma ação do histórico (Ctrl+Z desfaz). -->
<script lang="ts">
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import { fmt, t } from '../../i18n';
  import { ipc, type GenreCount } from '../../ipc';
  import { deletableEmpty, isFamily, isUnused, stylesOf, topLevel } from '../../genres';
  import { genreOp, lib } from '../../stores/library.svelte';

  let { onclose }: { onclose: () => void } = $props();

  let newName = $state('');
  /** Linha com o painel de mesclar/excluir aberto. */
  let acting = $state<{ id: number; kind: 'merge' | 'delete' } | null>(null);
  let target = $state<string>('');
  let editing = $state<number | null>(null);

  const genres = $derived(lib.genres);
  /** Mostra também os gêneros sem música e sem estrela (por padrão ficam ocultos). */
  let showEmpty = $state(false);
  /** Criados agora: ficam à vista mesmo vazios, senão sumiriam assim que fossem adicionados. */
  let fresh = $state<number[]>([]);
  const visible = (g: GenreCount): boolean => showEmpty || fresh.includes(g.id) || !isUnused(genres, g);
  const unusedCount = $derived(genres.filter((g) => isUnused(genres, g)).length);
  const deletable = $derived(deletableEmpty(genres).length);
  /** Cada família logo acima dos estilos dela. */
  const ordered = $derived(
    topLevel(genres)
      .flatMap((g) => [g, ...stylesOf(genres, g.id)])
      .filter(visible),
  );

  async function deleteEmpty(): Promise<void> {
    await genreOp(() => ipc.genreDeleteEmpty());
  }
  /** Quem pode ser a família de `g`: gêneros soltos, ou já famílias (só dois níveis). */
  const parentOptions = (g: GenreCount) => topLevel(genres).filter((x) => x.id !== g.id);

  async function setParent(g: GenreCount, value: string): Promise<void> {
    await genreOp(() => ipc.genreSetParent(g.id, value === '' ? null : Number(value)));
  }

  async function add(): Promise<void> {
    const name = newName.trim();
    if (!name) return;
    if (await genreOp(() => ipc.genreCreate(name))) {
      newName = '';
      const made = lib.genres.find((g) => g.name.toLowerCase() === name.toLowerCase());
      if (made) fresh = [...fresh, made.id];
    }
  }

  async function rename(id: number, el: HTMLInputElement, old: string): Promise<void> {
    editing = null;
    const name = el.value.trim();
    if (!name || name === old) return;
    if (!(await genreOp(() => ipc.genreRename(id, name)))) el.value = old;
  }

  function open(id: number, kind: 'merge' | 'delete'): void {
    acting = { id, kind };
    // Mesclar exige destino; excluir pode deixar as faixas sem gênero.
    target = kind === 'merge' ? String(genres.find((g) => g.id !== id)?.id ?? '') : '';
  }

  async function confirm(): Promise<void> {
    const a = acting;
    if (!a) return;
    const dest = target === '' ? null : Number(target);
    acting = null;
    if (a.kind === 'merge') {
      if (dest !== null) await genreOp(() => ipc.genreMerge(a.id, dest));
    } else {
      await genreOp(() => ipc.genreDelete(a.id, dest));
    }
  }

  function onkey(e: KeyboardEvent): void {
    const el = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') el.blur();
    if (e.key === 'Escape') {
      e.stopPropagation();
      el.value = el.defaultValue;
      editing = null;
      el.blur();
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && !editing && onclose()} />

<div class="backdrop" role="presentation" onclick={onclose}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('genres-title')} onclick={(e) => e.stopPropagation()} onkeydown={() => {}} tabindex="-1">
    <header>
      <Icon name="settings" size={18} />
      <h2>{t('genres-title')}</h2>
      <button class="close" aria-label={t('history-close')} onclick={onclose}><Icon name="x" /></button>
    </header>

    <form class="add" onsubmit={(e) => (e.preventDefault(), add())}>
      <input bind:value={newName} placeholder={t('genres-new-placeholder')} aria-label={t('genres-new')} />
      <Button kind="outline" icon="plus" disabled={!newName.trim()} onclick={add}>{t('genres-add')}</Button>
    </form>

    <div class="empties">
      <label class="show">
        <input type="checkbox" bind:checked={showEmpty} />
        {t('genres-show-empty', { count: unusedCount })}
      </label>
      <span class="sp"></span>
      <button class="cleanup" disabled={deletable === 0} title={t('genres-delete-empty-hint')} onclick={deleteEmpty}>
        <Icon name="trash" size={14} />{t('genres-delete-empty', { count: deletable })}
      </button>
    </div>

    <div class="list">
      <div class="head">
        <span></span><span></span><span>{t('genres-title')}</span><span>{t('genres-family')}</span><span>{t('genres-aliases')}</span><span class="r">{t('genres-tracks')}</span><span></span>
      </div>
      {#each ordered as g (g.id)}
        <div class="row" class:child={g.parent !== null}>
          <button
            class="fav"
            class:on={g.favorite}
            aria-pressed={g.favorite}
            aria-label={t('genres-favorite')}
            title={t('genres-favorite')}
            onclick={() => genreOp(() => ipc.genreSetFavorite(g.id, !g.favorite))}
          >★</button>
          <label class="color" title={t('genres-color')}>
            <input
              type="color"
              value={g.color}
              aria-label={t('genres-color')}
              onchange={(e) => genreOp(() => ipc.genreSetColor(g.id, e.currentTarget.value.toUpperCase()))}
            />
            <i style:background={g.color}></i>
          </label>
          <input
            class="name"
            value={g.name}
            aria-label={g.name}
            onfocus={() => (editing = g.id)}
            onkeydown={onkey}
            onblur={(e) => rename(g.id, e.currentTarget, g.name)}
          />
          {#if isFamily(genres, g.id)}
            <span class="famtag" title={t('genres-family-locked')}>{t('genres-family-tag', { count: stylesOf(genres, g.id).length })}</span>
          {:else}
            <select class="famsel" aria-label={t('genres-family-aria', { name: g.name })} value={g.parent === null ? '' : String(g.parent)} onchange={(e) => setParent(g, e.currentTarget.value)}>
              <option value="">{t('genres-family-none')}</option>
              {#each parentOptions(g) as x (x.id)}<option value={String(x.id)}>{x.name}</option>{/each}
            </select>
          {/if}
          <span class="aliases">
            {#each g.aliases as a (a)}<span class="chip">{a}</span>{/each}
          </span>
          <span class="n num">{fmt.number(g.tracks)}</span>
          <span class="actions">
            <button onclick={() => open(g.id, 'merge')} disabled={genres.length < 2}>{t('genres-merge')}</button>
            <button class="danger" aria-label={t('genres-delete')} title={t('genres-delete')} onclick={() => open(g.id, 'delete')}>
              <Icon name="trash" size={14} />
            </button>
          </span>
        </div>
        {#if acting?.id === g.id}
          <div class="panel">
            <span>{acting.kind === 'merge' ? t('genres-merge-into') : t('genres-delete-to')}</span>
            <select bind:value={target}>
              {#if acting.kind === 'delete'}<option value="">{t('genres-no-genre')}</option>{/if}
              {#each genres.filter((x) => x.id !== g.id) as x (x.id)}<option value={String(x.id)}>{x.name}</option>{/each}
            </select>
            <Button kind="ghost" onclick={() => (acting = null)}>{t('genres-cancel')}</Button>
            <Button kind={acting.kind === 'delete' ? 'outline' : 'primary'} onclick={confirm}>
              {acting.kind === 'merge' ? t('genres-merge') : t('genres-delete')}
            </Button>
          </div>
        {/if}
      {:else}
        <p class="empty">{t('genres-none')}</p>
      {/each}
    </div>
    <p class="hint">{t('genres-hint')}</p>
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
    width: 900px;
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
  .add {
    display: flex;
    gap: 8px;
  }
  .add input {
    flex: 1;
    height: 32px;
    padding: 0 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .add input:focus,
  .name:focus {
    outline: none;
    border-color: var(--accent);
  }
  .empties {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .show {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .show input {
    accent-color: var(--accent);
  }
  .sp {
    flex: 1;
  }
  .cleanup {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .cleanup:hover:not(:disabled) {
    color: var(--danger);
    border-color: var(--danger);
  }
  .cleanup:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .list {
    min-height: 0;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: 26px 28px minmax(120px, 1.2fr) 130px 1.2fr 56px 130px;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
  }
  .head {
    position: sticky;
    top: 0;
    background: var(--surface-2);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .r,
  .n {
    text-align: right;
  }
  .row {
    border-top: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  }
  .row.child {
    padding-left: 26px;
  }
  .famsel {
    min-width: 0;
    height: 26px;
    padding: 0 6px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font: inherit;
    font-size: 11.5px;
  }
  .famtag {
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 600;
  }
  .fav {
    background: none;
    border: 0;
    font-size: 15px;
    color: var(--text-dim);
    cursor: pointer;
  }
  .fav.on {
    color: var(--warning);
  }
  .color {
    position: relative;
    display: block;
    width: 20px;
    height: 20px;
    cursor: pointer;
  }
  .color input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .color i {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 50%;
    border: 2px solid var(--surface-1);
    box-shadow: 0 0 0 1px var(--border);
  }
  .name {
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
  }
  .name:hover {
    border-color: var(--border);
  }
  .aliases {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    padding: 1px 8px;
    background: var(--surface-3);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 11px;
  }
  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }
  .actions button {
    display: flex;
    align-items: center;
    padding: 3px 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font-size: 11.5px;
    cursor: pointer;
  }
  .actions button:hover:not(:disabled) {
    color: var(--accent);
    border-color: var(--accent);
  }
  .actions button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .actions .danger:hover:not(:disabled) {
    color: var(--danger);
    border-color: var(--danger);
  }
  .panel {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px 10px 46px;
    background: color-mix(in srgb, var(--accent) 8%, transparent);
    font-size: 12px;
    color: var(--text-muted);
  }
  .panel select {
    height: 28px;
    padding: 0 8px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12px;
  }
  .empty {
    margin: 24px;
    text-align: center;
    color: var(--text-dim);
  }
  .hint {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-dim);
  }
</style>
