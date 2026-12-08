<!-- Navegação lateral da biblioteca (protótipo 04): visões, listas inteligentes, gêneros e pastas. -->
<script lang="ts">
  let { onmanage }: { onmanage: () => void } = $props();

  import Icon, { type IconName } from '../ui/Icon.svelte';
  import { fmt, t } from '../../i18n';
  import type { View } from '../../ipc';
  import {
    addToPlaylist,
    createPlaylist,
    createSmart,
    deletePlaylist,
    deleteSmart,
    drag,
    hasFilter,
    initLibrary,
    lib,
    movePlaylist,
    openPlaylist,
    openSmart,
    playlistRequest,
    renamePlaylist,
    renameSmart,
    saveSmartFilter,
    setFolder,
    setView,
    smartChanged,
  } from '../../stores/library.svelte';
  import { displayName, familyOf, isUnused, stylesOf, topLevel, treeTracks } from '../../genres';
  import { fam } from '../../stores/families.svelte';
  import { tidy, type MenuItem } from '../../contextmenu';
  import { failToast } from '../../menus';
  import { showMenu } from '../../stores/contextMenu.svelte';
  import { genreOp } from '../../stores/library.svelte';
  import { ipc, type GenreCount } from '../../ipc';
  import { addFolderAndScan, removeSourceByRoot, sourceAbsolute, workspace } from '../../stores/workspace.svelte';
  import { toast } from '../../stores/toast.svelte';
  import type { ManualPlaylist, SmartList, SourceFolders } from '../../ipc';

  const views = $derived<{ view: View; key: string; icon: IconName; count: number | undefined; warn?: boolean }[]>([
    { view: 'all', key: 'lib-view-all', icon: 'music', count: lib.stats?.total },
    { view: 'no-genre', key: 'lib-view-no-genre', icon: 'alert', count: lib.stats?.missing_genre, warn: true },
    { view: 'genre-unconfirmed', key: 'lib-view-genre-unconfirmed', icon: 'check', count: lib.stats?.genre_unconfirmed },
    { view: 'no-bpm', key: 'lib-view-no-bpm', icon: 'waveform', count: lib.stats?.missing_bpm, warn: true },
    { view: 'dirty', key: 'lib-view-dirty', icon: 'pencil', count: lib.pending },
    { view: 'review', key: 'lib-view-review', icon: 'trash', count: undefined },
    { view: 'unreadable', key: 'lib-view-unreadable', icon: 'x', count: lib.stats?.corrupt },
    { view: 'missing', key: 'lib-view-missing', icon: 'trash', count: lib.stats?.missing_files },
  ]);

  /** Pastas abertas na árvore, por `fonte:caminho`. */
  let open = $state<Record<string, boolean>>({});

  const baseName = (p: string): string => p.replace(/[\/]+$/, '').split(/[\/]/).pop() || p;
  const depth = (path: string): number => path.split('/').length - 1;
  const parentOf = (path: string): string => path.slice(0, Math.max(0, path.lastIndexOf('/')));

  /** Pastas visíveis de uma fonte: só as que têm todos os ancestrais abertos. */
  function visible(src: SourceFolders): SourceFolders['folders'] {
    return src.folders.filter((f) => {
      for (let p = parentOf(f.path); p !== ''; p = parentOf(p)) if (!open[`${src.id}:${p}`]) return false;
      return true;
    });
  }
  const hasChildren = (src: SourceFolders, path: string): boolean =>
    src.folders.some((f) => f.path.startsWith(path + '/'));
  const isOn = (src: number, path: string): boolean =>
    lib.activeSmart === null && lib.query.folder?.source === src && lib.query.folder.path === path;

  /** Lista de gêneros completa (`true`) ou só os favoritos (`false`); lembra a escolha. */
  let genresOpen = $state(localStorage.getItem('djpro.sidebar.genresOpen') === '1');
  const COLLAPSED_FALLBACK = 6;

  function toggleGenres(): void {
    genresOpen = !genresOpen;
    localStorage.setItem('djpro.sidebar.genresOpen', genresOpen ? '1' : '0');
  }

  /** Famílias abertas na árvore de gêneros (por id); lembra a escolha. */
  let famOpen = $state<Record<number, boolean>>(JSON.parse(localStorage.getItem('djpro.sidebar.families') ?? '{}') as Record<number, boolean>);

  function toggleFamily(id: number): void {
    famOpen[id] = !famOpen[id];
    localStorage.setItem('djpro.sidebar.families', JSON.stringify(famOpen));
  }

  const pickedGenre = $derived(lib.genres.find((g) => g.id === lib.query.genre));

  /** Recolhida: favoritos (ou, sem favoritos, os mais usados) e o gênero escolhido no momento. */
  const shownTops = $derived.by(() => {
    // Gêneros sem música e sem estrela ficam ocultos (o escolhido no momento continua à vista).
    const tops = topLevel(lib.genres).filter((g) => !isUnused(lib.genres, g) || g.id === lib.query.genre);
    if (genresOpen) return tops;
    // Uma família aparece se ela ou algum estilo dela é favorito.
    const favorites = tops.filter((g) => g.favorite || stylesOf(lib.genres, g.id).some((s) => s.favorite));
    const base = favorites.length
      ? favorites
      : [...tops].sort((a, b) => treeTracks(lib.genres, b) - treeTracks(lib.genres, a)).slice(0, COLLAPSED_FALLBACK);
    const picked = pickedGenre && (pickedGenre.parent === null ? pickedGenre : familyOf(lib.genres, pickedGenre));
    return picked && !base.includes(picked) ? [...base, picked] : base;
  });
  const hiddenGenres = $derived(
    topLevel(lib.genres).filter((g) => !isUnused(lib.genres, g) || g.id === lib.query.genre).length - shownTops.length,
  );

  /** As linhas da árvore: gênero solto ou família e, se aberta, os estilos dela. */
  const genreRows = $derived(
    shownTops.flatMap((g) => {
      const styles = stylesOf(lib.genres, g.id).filter((s) => !isUnused(lib.genres, s) || s.id === lib.query.genre);
      const open = !!famOpen[g.id] || (!!pickedGenre && pickedGenre.parent === g.id);
      return [
        { g, child: false, family: styles.length > 0, open },
        ...(open ? styles.map((s) => ({ g: s, child: true, family: false, open: false })) : []),
      ];
    }),
  );

  /** Fonte aguardando confirmação de remoção. */
  let removing = $state<number | null>(null);

  async function confirmRemove(src: SourceFolders): Promise<void> {
    removing = null;
    if (!(await removeSourceByRoot(src.root_path))) {
      toast(workspace.error ?? t('folders-remove-failed'), 'error');
      return;
    }
    if (lib.query.folder?.source === src.id) setView('all');
    await initLibrary();
    toast(t('folders-removed', { name: baseName(src.root_path) }));
  }

  /** Nome sendo digitado: lista nova (`id` null) ou renomeando uma existente. */
  let naming = $state<{ id: number | null; name: string } | null>(null);

  async function commitName(): Promise<void> {
    const n = naming;
    naming = null;
    if (!n || !n.name.trim()) return;
    if (n.id == null) await createSmart(n.name);
    else await renameSmart(n.id, n.name);
  }

  function nameKey(e: KeyboardEvent): void {
    if (e.key === 'Enter') void commitName();
    else if (e.key === 'Escape') naming = null;
  }

  /** Foca o campo assim que aparece. */
  function focus(el: HTMLInputElement): void {
    el.focus();
    el.select();
  }

  // ---- Playlists manuais ----

  /** Nome sendo digitado: playlist/pasta nova (`id` null) ou renomeando; `tracks` entram já na criação. */
  let pnaming = $state<{ id: number | null; name: string; parent: number | null; folder: boolean; tracks: number[] } | null>(null);
  let plOpen = $state<Record<number, boolean>>({});
  /** Playlist sobre a qual o DJ está soltando faixas. */
  let dropOver = $state<number | null>(null);

  // A tabela e o menu pedem "nova playlist com estas faixas": abre o campo de nome aqui.
  $effect(() => {
    const tracks = playlistRequest.tracks;
    if (!tracks) return;
    pnaming = { id: null, name: '', parent: null, folder: false, tracks };
    playlistRequest.tracks = null;
  });

  /** Árvore achatada: pastas primeiro, só as filhas das pastas abertas. */
  const playlistRows = $derived.by(() => {
    const out: { p: ManualPlaylist; depth: number }[] = [];
    const walk = (parent: number | null, depth: number): void => {
      const kids = lib.playlists
        .filter((p) => p.parent_id === parent)
        .sort((a, b) => Number(b.is_folder) - Number(a.is_folder));
      for (const p of kids) {
        out.push({ p, depth });
        if (p.is_folder && plOpen[p.id]) walk(p.id, depth + 1);
      }
    };
    walk(null, 0);
    return out;
  });

  function startNew(parent: number | null, folder: boolean): void {
    if (parent != null) plOpen[parent] = true;
    pnaming = { id: null, name: '', parent, folder, tracks: [] };
  }

  async function commitPlaylistName(): Promise<void> {
    const n = pnaming;
    pnaming = null;
    if (!n || !n.name.trim()) return;
    if (n.id != null) {
      await renamePlaylist(n.id, n.name);
      return;
    }
    const id = await createPlaylist(n.name, n.parent, n.folder, n.tracks);
    if (id != null && !n.folder) openPlaylist(id);
  }

  function playlistNameKey(e: KeyboardEvent): void {
    if (e.key === 'Enter') void commitPlaylistName();
    else if (e.key === 'Escape') pnaming = null;
  }

  function dropOnPlaylist(e: DragEvent, p: ManualPlaylist): void {
    e.preventDefault();
    dropOver = null;
    if (!p.is_folder && drag.ids.length) void addToPlaylist(p.id, drag.ids);
  }

  function playlistMenu(p: ManualPlaylist): MenuItem[] {
    const folders = lib.playlists.filter((f) => f.is_folder && f.id !== p.id && f.id !== p.parent_id);
    return tidy([
      !p.is_folder && { label: t('menu-playlist-open'), icon: 'list', primary: true, run: () => openPlaylist(p.id) },
      p.is_folder && { label: t('menu-playlist-new-here'), icon: 'plus', primary: true, run: () => startNew(p.id, false) },
      p.is_folder && { label: t('menu-playlist-folder-here'), icon: 'folderPlus', run: () => startNew(p.id, true) },
      { label: t('menu-playlist-rename'), icon: 'pencil', run: () => void (pnaming = { id: p.id, name: p.name, parent: p.parent_id, folder: p.is_folder, tracks: [] }) },
      (folders.length > 0 || p.parent_id != null) && { kind: 'separator' as const },
      p.parent_id != null && { label: t('menu-playlist-move-root'), icon: 'folder', run: () => void movePlaylist(p.id, null) },
      ...folders.map((f) => ({ label: t('menu-playlist-move-to', { name: f.name }), icon: 'folder' as const, run: () => void movePlaylist(p.id, f.id) })),
      { kind: 'separator' },
      { label: t('menu-playlist-delete'), icon: 'trash', danger: true, run: () => void deletePlaylist(p.id) },
    ]);
  }

  function genreMenu(g: GenreCount): MenuItem[] {
    return tidy([
      { kind: 'header', label: g.name },
      { label: t('menu-genre-show'), icon: 'list', primary: true, run: () => setView('all', g.id) },
      {
        label: g.favorite ? t('menu-genre-unfavorite') : t('menu-genre-favorite'),
        icon: 'sparkle',
        run: () => void genreOp(() => ipc.genreSetFavorite(g.id, !g.favorite)),
      },
      { kind: 'separator' },
      { label: t('menu-genre-manage'), icon: 'settings', run: onmanage },
    ]);
  }

  function smartMenu(l: SmartList): MenuItem[] {
    return [
      { label: t('menu-smart-open'), icon: 'list', primary: true, run: () => openSmart(l) },
      { label: t('menu-smart-rename'), icon: 'pencil', run: () => void (naming = { id: l.id, name: l.name }) },
      { kind: 'separator' },
      { label: t('menu-smart-delete'), icon: 'trash', danger: true, run: () => deleteSmart(l.id) },
    ];
  }

  async function revealFolder(path: string): Promise<void> {
    try {
      await ipc.folderReveal(path);
    } catch (e) {
      failToast(e);
    }
  }

  function folderMenu(src: SourceFolders, path: string): MenuItem[] {
    const abs = path ? `${src.root_path}/${path}` : src.root_path;
    return tidy([
      { label: t('menu-folder-show'), icon: 'list', primary: true, run: () => setFolder(src.id, path) },
      { label: t('menu-folder-reveal'), icon: 'folder', run: () => revealFolder(abs) },
      !path && { kind: 'separator' as const },
      !path && { label: t('menu-folder-remove'), icon: 'trash', danger: true, run: () => void (removing = src.id) },
    ]);
  }

  const visibleViews = $derived(
    views.filter((v) => v.view === 'all' || v.view === 'no-genre' || v.view === 'no-bpm' || v.view === 'dirty' || v.view === 'review' || (v.count ?? 0) > 0),
  );
</script>

<aside>
  <h3>{t('lib-section-library')}</h3>
  {#each visibleViews as v (v.view)}
    <button
      class:on={lib.query.view === v.view && lib.query.genre === null && lib.query.folder === null && lib.activeSmart === null && lib.query.playlist == null}
      onclick={() => setView(v.view)}
    >
      <span class="ico" class:warn={v.warn}><Icon name={v.icon} /></span>
      {t(v.key)}
      {#if v.count !== undefined}<span class="n num">{fmt.number(v.count)}</span>{/if}
    </button>
  {/each}

  <h3 class="with-action">
    {t('smart-section')}
    <button
      class="manage"
      aria-label={t('smart-save')}
      title={hasFilter() ? t('smart-save') : t('smart-save-hint')}
      disabled={!hasFilter()}
      onclick={() => (naming = { id: null, name: '' })}
    >
      <Icon name="plus" size={13} />
    </button>
  </h3>
  {#if naming?.id === null}
    <input
      class="naming"
      placeholder={t('smart-name-placeholder')}
      aria-label={t('smart-name-placeholder')}
      bind:value={naming.name}
      onkeydown={nameKey}
      onblur={commitName}
      use:focus
    />
  {/if}
  {#each lib.smartLists as l (l.id)}
    {#if naming?.id === l.id}
      <input
        class="naming"
        aria-label={t('smart-rename')}
        bind:value={naming.name}
        onkeydown={nameKey}
        onblur={commitName}
        use:focus
      />
    {:else}
      <div role="presentation" class="srcrow" class:on={lib.activeSmart === l.id} oncontextmenu={(e) => showMenu(e, smartMenu(l))}>
        <button class="src" onclick={() => openSmart(l)} ondblclick={() => (naming = { id: l.id, name: l.name })}>
          <Icon name="list" />
          <span class="name">{l.name}</span>
          <span class="n num">{fmt.number(l.count)}</span>
        </button>
        <span class="tools">
          <button class="tool" aria-label={t('smart-rename')} title={t('smart-rename')} onclick={() => (naming = { id: l.id, name: l.name })}>
            <Icon name="pencil" size={12} />
          </button>
          <button class="tool rmv" aria-label={t('smart-delete')} title={t('smart-delete')} onclick={() => deleteSmart(l.id)}>
            <Icon name="x" size={12} />
          </button>
        </span>
      </div>
      {#if lib.activeSmart === l.id && smartChanged()}
        <button class="more" onclick={() => saveSmartFilter(l.id)}>{t('smart-update')}</button>
      {/if}
    {/if}
  {:else}
    {#if naming?.id !== null}<p class="hint">{t('smart-empty')}</p>{/if}
  {/each}

  <h3 class="with-action">
    {t('playlist-section')}
    <span class="pl-actions">
      <button class="manage" aria-label={t('playlist-new-folder')} title={t('playlist-new-folder')} onclick={() => startNew(null, true)}>
        <Icon name="folderPlus" size={14} />
      </button>
      <button class="manage" aria-label={t('playlist-new')} title={t('playlist-new')} onclick={() => startNew(null, false)}>
        <Icon name="plus" size={13} />
      </button>
    </span>
  </h3>
  {#if pnaming?.id === null && pnaming.parent === null}
    {@render nameField()}
  {/if}
  {#each playlistRows as { p, depth } (p.id)}
    {#if pnaming?.id === p.id}
      {@render nameField()}
    {:else}
      <div
        role="presentation"
        class="srcrow"
        class:on={lib.query.playlist === p.id}
        class:drop={dropOver === p.id}
        style:padding-left="{depth * 14}px"
        oncontextmenu={(e) => showMenu(e, playlistMenu(p))}
        ondragover={(e) => {
          if (p.is_folder || !drag.ids.length) return;
          e.preventDefault();
          dropOver = p.id;
        }}
        ondragleave={() => (dropOver = null)}
        ondrop={(e) => dropOnPlaylist(e, p)}
      >
        <button
          class="src"
          onclick={() => (p.is_folder ? (plOpen[p.id] = !plOpen[p.id]) : openPlaylist(p.id))}
          ondblclick={() => (pnaming = { id: p.id, name: p.name, parent: p.parent_id, folder: p.is_folder, tracks: [] })}
        >
          {#if p.is_folder}
            <Icon name={plOpen[p.id] ? 'down' : 'chevron'} size={12} />
            <Icon name="folder" />
          {:else}
            <Icon name="music" />
          {/if}
          <span class="name">{p.name}</span>
          {#if !p.is_folder}<span class="n num">{fmt.number(p.count)}</span>{/if}
        </button>
        <span class="tools">
          <button class="tool" aria-label={t('menu-playlist-rename')} title={t('menu-playlist-rename')} onclick={() => (pnaming = { id: p.id, name: p.name, parent: p.parent_id, folder: p.is_folder, tracks: [] })}>
            <Icon name="pencil" size={12} />
          </button>
          <button class="tool rmv" aria-label={t('menu-playlist-delete')} title={t('menu-playlist-delete')} onclick={() => deletePlaylist(p.id)}>
            <Icon name="x" size={12} />
          </button>
        </span>
      </div>
    {/if}
    {#if p.is_folder && plOpen[p.id] && pnaming?.id === null && pnaming.parent === p.id}
      <div style:padding-left="{(depth + 1) * 14}px">{@render nameField()}</div>
    {/if}
  {:else}
    {#if pnaming === null}<p class="hint">{t('playlist-empty')}</p>{/if}
  {/each}

  {#if lib.genres.length}
    <h3 class="with-action" data-tour="genres-header">
      {t('lib-section-genres')}
      <button class="manage" data-tour="genres-manage" aria-label={t('genres-manage')} title={t('genres-manage')} onclick={onmanage}>
        <Icon name="settings" size={13} />
      </button>
    </h3>
    {#each genreRows as r (r.g.id)}
      {@const on = lib.query.genre === r.g.id && lib.query.folder === null && lib.activeSmart === null}
      {#if r.family || r.child}
        <!-- Família (com a seta) ou estilo dela: o clique na família lista as faixas dela e dos estilos. -->
        <div role="presentation" class="row" class:on style:padding-left="{r.child ? 22 : 8}px" data-tour={r.family ? 'family-row' : undefined} oncontextmenu={(e) => showMenu(e, genreMenu(r.g))}>
          {#if r.family}
            <button
              class="twisty"
              class:open={r.open}
              aria-label={t('lib-family-toggle', { name: r.g.name })}
              aria-expanded={r.open}
              onclick={() => toggleFamily(r.g.id)}
            ><Icon name="chevron" size={12} /></button>
          {:else}<span class="twisty"></span>{/if}
          <button class="sub" onclick={() => setView('all', r.g.id)}>
            <span class="dot" style:background={r.g.color}></span>
            <span class="name">{displayName(lib.genres, r.g, fam.short)}</span>
            <span class="n num">{fmt.number(r.family ? treeTracks(lib.genres, r.g) : r.g.tracks)}</span>
          </button>
        </div>
      {:else}
        <button class:on onclick={() => setView('all', r.g.id)} oncontextmenu={(e) => showMenu(e, genreMenu(r.g))}>
          <span class="dot" style:background={r.g.color}></span>
          {r.g.name}
          <span class="n num">{fmt.number(r.g.tracks)}</span>
        </button>
      {/if}
    {/each}
    {#if hiddenGenres > 0 || genresOpen}
      <button class="more" aria-expanded={genresOpen} onclick={toggleGenres}>
        {genresOpen ? t('genres-less') : t('genres-more', { count: hiddenGenres })}
      </button>
    {/if}
  {/if}

  <h3 class="with-action">
    {t('lib-section-folders')}
    <button class="manage" aria-label={t('folders-add')} title={t('folders-add-hint')} onclick={addFolderAndScan}>
      <Icon name="folderPlus" size={14} />
    </button>
  </h3>
  {#each lib.folders as src (src.id)}
    <div role="presentation" class="srcrow" class:on={isOn(src.id, '')} oncontextmenu={(e) => showMenu(e, folderMenu(src, ''))}>
      <button class="src" title={src.root_path} onclick={() => setFolder(src.id, '')}>
        <Icon name="folder" />
        <span class="name">{baseName(src.root_path)}</span>
        <span class="n num">{fmt.number(src.tracks)}</span>
      </button>
      <button class="rm" aria-label={t('folders-remove')} title={t('folders-remove')} onclick={() => (removing = src.id)}>
        <Icon name="x" size={12} />
      </button>
    </div>
    {#if removing === src.id}
      <div class="confirm" role="alertdialog" aria-label={t('folders-remove')}>
        <p>{t('folders-remove-confirm', { name: baseName(src.root_path), count: src.tracks })}</p>
        <div class="acts">
          <button class="danger" onclick={() => confirmRemove(src)}>{t('folders-remove-yes')}</button>
          <button onclick={() => (removing = null)}>{t('folders-remove-no')}</button>
        </div>
      </div>
    {/if}
    {#each visible(src) as f (f.path)}
      {@const key = `${src.id}:${f.path}`}
      <div role="presentation" class="row" style:padding-left="{8 + (depth(f.path) + 1) * 14}px" class:on={isOn(src.id, f.path)} oncontextmenu={(e) => showMenu(e, folderMenu(src, f.path))}>
        {#if hasChildren(src, f.path)}
          <button
            class="twisty"
            class:open={open[key]}
            aria-label={open[key] ? t('folders-collapse') : t('folders-expand')}
            onclick={() => (open[key] = !open[key])}
          ><Icon name="chevron" size={12} /></button>
        {:else}<span class="twisty"></span>{/if}
        <button class="sub" title={f.path} onclick={() => setFolder(src.id, f.path)}>
          <span class="name">{baseName(f.path)}</span>
          <span class="n num">{fmt.number(f.tracks)}</span>
        </button>
      </div>
    {/each}
  {:else}
    {#each workspace.current?.config.sources ?? [] as _, i (i)}
      <div class="folder"><Icon name="folder" /> <span>{sourceAbsolute(i)}</span></div>
    {/each}
  {/each}
</aside>

{#snippet nameField()}
  {#if pnaming}
    <input
      class="naming"
      placeholder={pnaming.folder ? t('playlist-folder-placeholder') : t('playlist-name-placeholder')}
      aria-label={pnaming.folder ? t('playlist-folder-placeholder') : t('playlist-name-placeholder')}
      bind:value={pnaming.name}
      onkeydown={playlistNameKey}
      onblur={commitPlaylistName}
      use:focus
    />
  {/if}
{/snippet}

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
  h3 .manage:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .naming {
    width: 100%;
    height: 28px;
    padding: 0 8px;
    background: var(--surface-2);
    border: 1px solid var(--accent);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .hint {
    margin: 0 8px;
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .pl-actions {
    display: inline-flex;
    gap: 2px;
  }
  .srcrow.drop {
    outline: 1px dashed var(--accent);
    outline-offset: -1px;
  }
  .tools {
    position: absolute;
    right: 4px;
    top: 5px;
    display: flex;
    gap: 2px;
    opacity: 0;
  }
  .srcrow:hover .tools,
  .tools:focus-within {
    opacity: 1;
  }
  .tool {
    width: 18px;
    height: 18px;
    padding: 0;
    justify-content: center;
    background: var(--surface-1);
    color: var(--text-dim);
  }
  .tool:hover {
    color: var(--text);
  }
  .tool.rmv:hover {
    color: var(--danger);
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
  button.more {
    height: 24px;
    color: var(--accent);
    font-size: 11.5px;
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
  .src {
    padding-right: 8px;
  }
  .srcrow {
    position: relative;
    border-radius: var(--radius-md);
  }
  .srcrow.on .src {
    background: var(--surface-3);
    color: var(--text);
    font-weight: 600;
  }
  .rm {
    position: absolute;
    right: 4px;
    top: 5px;
    width: 18px;
    height: 18px;
    padding: 0;
    justify-content: center;
    background: var(--surface-1);
    color: var(--text-dim);
    opacity: 0;
  }
  .srcrow:hover .rm,
  .rm:focus-visible {
    opacity: 1;
  }
  .srcrow:hover .n {
    opacity: 0;
  }
  .rm:hover {
    color: var(--danger);
  }
  .confirm {
    margin: 2px 4px 6px;
    padding: 8px 10px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    font-size: 11.5px;
    color: var(--text-muted);
  }
  .confirm p {
    margin: 0 0 8px;
  }
  .acts {
    display: flex;
    gap: 6px;
  }
  .acts button {
    width: auto;
    height: 24px;
    padding: 0 10px;
    background: var(--surface-3);
    color: var(--text);
    font-size: 11.5px;
  }
  .acts .danger {
    background: var(--danger);
    color: var(--accent-contrast);
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row {
    display: flex;
    align-items: center;
    height: 28px;
    padding-right: 0;
    border-radius: var(--radius-md);
  }
  .row:hover {
    background: var(--surface-2);
  }
  .row.on {
    background: var(--surface-3);
  }
  .row.on .name {
    color: var(--text);
    font-weight: 600;
  }
  .row .sub {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 8px 0 2px;
    background: none;
  }
  .twisty {
    flex: none;
    width: 16px;
    height: 100%;
    padding: 0;
    justify-content: center;
    background: none;
    color: var(--text-dim);
  }
  button.twisty:hover {
    background: none;
    color: var(--text);
  }
  .twisty :global(svg) {
    transition: transform 0.12s;
  }
  .twisty.open :global(svg) {
    transform: rotate(90deg);
  }
  .folder span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
