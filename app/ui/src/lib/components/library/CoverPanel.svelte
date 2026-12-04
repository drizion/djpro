<!-- Capa no inspetor (spec §10.5): ver, trocar (arquivo, colar, pasta da faixa), remover e
     normalizar para CDJ/XDJ. Com várias faixas selecionadas, tudo vale para todas de uma vez. -->
<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import Icon from '../ui/Icon.svelte';
  import { t } from '../../i18n';
  import { ipc, type Artwork, type TrackRow } from '../../ipc';
  import {
    artworkFromBytes,
    artworkFromFile,
    artworkFromFolder,
    coverUrl,
    lib,
    normalizeArtwork,
    setArtwork,
    setArtworkNormalize,
  } from '../../stores/library.svelte';
  import { toast } from '../../stores/toast.svelte';

  let { rows }: { rows: TrackRow[] } = $props();

  const ids = $derived(rows.map((r) => r.id));
  const hashes = $derived([...new Set(rows.map((r) => r.artwork))]);
  /** Capa comum a todas, `undefined` se forem diferentes. */
  const common = $derived(hashes.length === 1 ? hashes[0] : undefined);
  const withCover = $derived(rows.filter((r) => r.artwork).length);
  /** Primeira faixa com capa: fonte de "usar esta capa em todas". */
  const firstWithCover = $derived(rows.find((r) => r.artwork));
  const shown = $derived(coverUrl(common ?? firstWithCover?.artwork ?? null));

  let info = $state<Artwork | null>(null);
  let busy = $state(false);
  let dragging = $state(false);

  // Dimensões e tipo da capa (uma faixa só).
  $effect(() => {
    const single = rows.length === 1 ? rows[0] : undefined;
    const key = single?.artwork;
    info = null;
    if (!single || !key) return;
    ipc.artworkInfo(single.id).then(
      (a) => {
        if (rows.length === 1 && rows[0]?.artwork === key) info = a;
      },
      () => {},
    );
  });

  async function run(task: () => Promise<unknown>): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await task();
    } finally {
      busy = false;
    }
  }

  async function choose(): Promise<void> {
    const file = await open({
      multiple: false,
      filters: [{ name: t('cover-filter'), extensions: ['jpg', 'jpeg', 'png', 'webp'] }],
    });
    if (typeof file === 'string') await run(() => artworkFromFile(file, ids));
  }

  async function fromImageBlob(blob: Blob): Promise<void> {
    await run(async () => artworkFromBytes(new Uint8Array(await blob.arrayBuffer()), ids));
  }

  async function paste(): Promise<void> {
    try {
      for (const item of await navigator.clipboard.read()) {
        const type = item.types.find((ty) => ty.startsWith('image/'));
        if (type) return fromImageBlob(await item.getType(type));
      }
    } catch (e) {
      console.warn(e);
    }
    toast(t('cover-paste-none'));
  }

  function onpaste(e: ClipboardEvent): void {
    const file = [...(e.clipboardData?.files ?? [])].find((f) => f.type.startsWith('image/'));
    if (!file) return;
    e.preventDefault();
    void fromImageBlob(file);
  }

  function ondrop(e: DragEvent): void {
    e.preventDefault();
    dragging = false;
    const file = [...(e.dataTransfer?.files ?? [])].find((f) => f.type.startsWith('image/'));
    if (file) void fromImageBlob(file);
  }

  const kind = (mime: string): string => mime.replace('image/', '').replace('jpeg', 'jpg').toUpperCase();
</script>

<section class="cover">
  <div
    class="frame"
    class:drag={dragging}
    role="button"
    tabindex="0"
    aria-label={t('cover-choose')}
    title={t('cover-paste-hint')}
    onclick={() => !busy && choose()}
    onkeydown={(e) => e.key === 'Enter' && !busy && choose()}
    {onpaste}
    ondragover={(e) => {
      e.preventDefault();
      dragging = true;
    }}
    ondragleave={() => (dragging = false)}
    {ondrop}
  >
    {#if shown}
      <img src={shown} alt="" class:dim={common === undefined} />
    {:else}
      <span class="none"><Icon name="image" size={28} /></span>
    {/if}
    {#if common === undefined}
      <span class="badge">{t('cover-various', { count: withCover, total: rows.length })}</span>
    {/if}
    {#if busy}<span class="busy"></span>{/if}
  </div>

  <p class="meta num">
    {#if info}
      {info.width} × {info.height} · {kind(info.mime)}
      {#if info.mime === 'image/jpeg' && info.width === info.height && info.width <= 800}
        <span class="ok"><Icon name="check" size={11} stroke={2.5} />{t('cover-cdj-ready')}</span>
      {/if}
    {:else if !withCover}
      {t('cover-none')}
    {/if}
  </p>

  <div class="actions">
    <button disabled={busy} onclick={choose}><Icon name="folder" size={13} />{t('cover-choose')}</button>
    <button disabled={busy} onclick={paste}>{t('cover-paste')}</button>
    <button disabled={busy} title={t('cover-folder-hint')} onclick={() => run(() => artworkFromFolder(ids))}>
      {t('cover-folder')}
    </button>
  </div>
  <div class="actions">
    {#if common === undefined && firstWithCover}
      <button
        disabled={busy}
        title={firstWithCover.title ?? firstWithCover.rel_path}
        onclick={() => run(async () => {
          const art = await ipc.artworkInfo(firstWithCover.id);
          if (art) await setArtwork(art.id, ids);
        })}
      >
        {t('cover-use-for-all', { count: rows.length })}
      </button>
    {/if}
    {#if withCover}
      <button disabled={busy} title={t('cover-normalize-hint')} onclick={() => run(() => normalizeArtwork(ids))}>
        {t('cover-normalize')}
      </button>
      <button class="danger" disabled={busy} onclick={() => run(() => setArtwork(null, ids))}>
        <Icon name="trash" size={13} />{t('cover-remove')}
      </button>
    {/if}
  </div>
  <label class="check">
    <input
      type="checkbox"
      checked={lib.artworkNormalize}
      onchange={(e) => setArtworkNormalize(e.currentTarget.checked)}
    />
    {t('cover-normalize-new')}
  </label>
</section>

<style>
  .cover {
    margin-bottom: 14px;
  }
  .frame {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    max-width: 240px;
    aspect-ratio: 1;
    margin: 0 auto;
    overflow: hidden;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    outline: none;
    cursor: pointer;
  }
  .frame:focus-visible,
  .frame.drag {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 30%, transparent);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  img.dim {
    opacity: 0.45;
  }
  .none {
    display: flex;
    color: var(--text-dim);
  }
  .badge {
    position: absolute;
    bottom: 8px;
    padding: 2px 8px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 11px;
    color: var(--text-muted);
  }
  .busy {
    position: absolute;
    inset: 0;
    background: color-mix(in srgb, var(--bg) 50%, transparent);
  }
  .meta {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 8px;
    min-height: 16px;
    margin: 6px 0 8px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .meta .ok {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--success);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    margin-bottom: 6px;
  }
  .actions button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font: inherit;
    font-size: 11.5px;
    cursor: pointer;
  }
  .actions button:hover:not(:disabled) {
    color: var(--accent);
    border-color: var(--accent);
  }
  .actions button.danger:hover:not(:disabled) {
    color: var(--danger);
    border-color: var(--danger);
  }
  .actions button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .check {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-muted);
    cursor: pointer;
  }
</style>
