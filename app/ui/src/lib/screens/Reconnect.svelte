<!-- Reconectar pastas (spec §5.3, §7.8): (1) pastas que não existem neste computador ganham uma
     raiz nova, com prévia; (2) faixas ausentes são procuradas em outras pastas pelo conteúdo.
     Tudo entra no histórico e se desfaz com Ctrl+Z. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { fmt, t, tError } from '../i18n';
  import { ipc, isIpcError, onRelocateProgress, type RelocateCandidate, type RemapPreview, type SourceStatus } from '../ipc';
  import { lib, refreshSidebar, reload, undo } from '../stores/library.svelte';
  import { go } from '../stores/router.svelte';
  import { toast } from '../stores/toast.svelte';

  let sources = $state<SourceStatus[]>([]);
  let loading = $state(true);
  /** Raiz nova escolhida para cada pasta, com a prévia do que muda. */
  let remap = $state<Record<number, { root: string; preview: RemapPreview | null; busy: boolean }>>({});

  let roots = $state<string[]>([]);
  let searching = $state(false);
  let candidates = $state<RelocateCandidate[] | null>(null);
  /** Escolhidos para religar (as correspondências exatas já vêm marcadas). */
  let chosen = $state<Record<number, boolean>>({});
  let applying = $state(false);
  /** Andamento da conferência do áudio (a camada cara da busca). */
  let audioProgress = $state<{ done: number; total: number } | null>(null);

  const missing = $derived(sources.reduce((n, s) => n + s.missing, 0));

  function fail(e: unknown): void {
    toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
  }

  async function load(): Promise<void> {
    loading = true;
    try {
      sources = await ipc.relocateSources();
    } catch (e) {
      fail(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    let off: (() => void) | undefined;
    void onRelocateProgress((p) => (audioProgress = { done: p.done, total: p.total ?? 0 })).then((f) => (off = f));
    return () => off?.();
  });

  async function pickRoot(s: SourceStatus): Promise<void> {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir !== 'string') return;
    remap[s.id] = { root: dir, preview: null, busy: true };
    try {
      const preview = await ipc.relocateRemapPreview(s.id, dir);
      remap[s.id] = { root: dir, preview, busy: false };
    } catch (e) {
      delete remap[s.id];
      fail(e);
    }
  }

  async function afterChange(can_undo: boolean, can_redo: boolean, message: string): Promise<void> {
    lib.canUndo = can_undo;
    lib.canRedo = can_redo;
    toast(message, 'info', {
      label: t('action-undo'),
      run: async () => {
        await undo();
        await load();
      },
    });
    await Promise.all([load(), reload(), refreshSidebar()]);
  }

  async function applyRemap(s: SourceStatus): Promise<void> {
    const r = remap[s.id];
    if (!r) return;
    r.busy = true;
    try {
      const res = await ipc.relocateRemapApply(s.id, r.root);
      delete remap[s.id];
      await afterChange(res.can_undo, res.can_redo, t('rc-remapped', { path: r.root }));
    } catch (e) {
      r.busy = false;
      fail(e);
    }
  }

  async function addRoot(): Promise<void> {
    const dir = await open({ directory: true, multiple: true });
    const list = typeof dir === 'string' ? [dir] : (dir ?? []);
    roots = [...new Set([...roots, ...list])];
  }

  async function search(): Promise<void> {
    if (!roots.length) return;
    searching = true;
    candidates = null;
    audioProgress = null;
    try {
      const found = await ipc.relocateSearch(roots);
      candidates = found;
      chosen = Object.fromEntries(found.map((c) => [c.row.id, c.exact]));
      if (found.some((c) => !c.inside)) toast(t('rc-outside-hint'), 'info');
    } catch (e) {
      fail(e);
    } finally {
      searching = false;
      audioProgress = null;
    }
  }

  const picked = $derived(candidates?.filter((c) => chosen[c.row.id]) ?? []);

  async function relink(): Promise<void> {
    if (!picked.length) return;
    applying = true;
    try {
      const res = await ipc.relocateApply(picked.map((c) => [c.row.id, c.path]));
      const done = res.action?.tracks.length ?? 0;
      if (res.skipped.length) toast(t('rc-skipped', { count: res.skipped.length }), 'error');
      candidates = candidates?.filter((c) => !chosen[c.row.id] || res.skipped.some((s) => s.track === c.row.id)) ?? null;
      await afterChange(res.can_undo, res.can_redo, t('rc-relinked', { count: done }));
    } catch (e) {
      fail(e);
    } finally {
      applying = false;
    }
  }

  const name = (c: RelocateCandidate): string => c.row.title ?? c.row.rel_path.split('/').pop() ?? '';
</script>

<AppShell active="library">
  <div class="page">
    <header>
      <button class="back" onclick={() => go('library')}><Icon name="chevron" size={14} /> {t('nav-library')}</button>
      <h1>{t('rc-title')}</h1>
      <p class="muted">{t('rc-explain')}</p>
      <div class="consolidate">
        <Button kind="outline" icon="folder" onclick={() => go('consolidate')}>{t('rc-consolidate')}</Button>
        <span class="muted">{t('rc-consolidate-hint')}</span>
      </div>
    </header>

    <section>
      <h2>{t('rc-sources')}</h2>
      {#if loading && !sources.length}
        <p class="muted">…</p>
      {/if}
      {#each sources as s (s.id)}
        {@const r = remap[s.id]}
        <div class="source" class:bad={!s.reachable}>
          <div class="info">
            <span class="state" class:ok={s.reachable}>{t(s.reachable ? 'rc-found' : 'rc-not-found')}</span>
            <code>{s.root}</code>
            <span class="muted num">
              {t('rc-tracks', { count: s.tracks })}{#if s.missing} · <em>{t('rc-missing', { count: s.missing })}</em>{/if}
            </span>
          </div>
          {#if r}
            <div class="remap">
              <span><Icon name="chevron" size={12} /> <code>{r.root}</code></span>
              {#if r.preview}
                <span class="num">
                  {t('rc-preview', { found: fmt.number(r.preview.found), missing: fmt.number(r.preview.missing), changed: fmt.number(r.preview.mismatched) })}
                </span>
              {:else}
                <span class="muted">{t('rc-checking')}</span>
              {/if}
              <span class="actions">
                <Button kind="ghost" onclick={() => delete remap[s.id]}>{t('genres-cancel')}</Button>
                <Button kind="primary" disabled={r.busy || !r.preview} onclick={() => applyRemap(s)}>{t('rc-apply-remap')}</Button>
              </span>
            </div>
          {:else}
            <Button kind={s.reachable ? 'ghost' : 'primary'} icon="folder" onclick={() => pickRoot(s)}>
              {t(s.reachable ? 'rc-change' : 'rc-locate')}
            </Button>
          {/if}
        </div>
      {/each}
    </section>

    <section>
      <h2>{t('rc-lost', { count: missing })}</h2>
      <p class="muted">{t('rc-lost-explain')}</p>
      <p class="muted">{t('rc-lost-hint-signature')}</p>
      <div class="roots">
        {#each roots as r (r)}
          <span class="chip"><code>{r}</code><button aria-label={t('rc-remove-root')} onclick={() => (roots = roots.filter((x) => x !== r))}><Icon name="x" size={11} /></button></span>
        {/each}
        <Button kind="ghost" icon="plus" onclick={addRoot}>{t('rc-add-root')}</Button>
      </div>
      <div class="row">
        {#if searching}
          <span class="muted num">
            {#if audioProgress}{t('rc-searching-audio', { done: fmt.number(audioProgress.done), total: fmt.number(audioProgress.total) })}{:else}{t('rc-searching')}{/if}
          </span>
          <Button kind="ghost" onclick={() => ipc.relocateCancel()}>{t('dup-sig-cancel')}</Button>
        {:else}
          <Button kind="outline" icon="search" disabled={!roots.length || !missing} onclick={search}>{t('rc-search')}</Button>
        {/if}
      </div>

      {#if candidates}
        {#if !candidates.length}
          <p class="muted">{t('rc-none')}</p>
        {:else}
          <div class="found">
            <div class="found-head">
              <span>{t('rc-candidates', { count: candidates.length })}</span>
              <Button kind="primary" disabled={applying || !picked.length} onclick={relink}>{t('rc-relink', { count: picked.length })}</Button>
            </div>
            {#each candidates as c (c.row.id)}
              <label class="cand" class:exact={c.exact} class:off={!c.inside}>
                <input type="checkbox" disabled={!c.inside} bind:checked={chosen[c.row.id]} />
                <span class="what">
                  <span><strong>{name(c)}</strong>{#if c.row.artist}<span class="muted"> · {c.row.artist}</span>{/if}</span>
                  <code class="old">{c.row.rel_path}</code>
                  <code class="new">{c.path}</code>
                </span>
                <span class="level" class:warn={!c.exact}>
                  {#if c.inside}
                    {t(`rc-level-${c.level}`)}{#if c.ambiguous} · {t('rc-ambiguous')}{/if}
                  {:else}
                    {t('rc-outside')}
                  {/if}
                </span>
              </label>
            {/each}
          </div>
        {/if}
      {/if}
    </section>
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px;
    display: grid;
    align-content: start;
    gap: 22px;
  }
  header h1 {
    margin: 6px 0 4px;
    font-size: 18px;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }
  .back :global(svg) {
    transform: rotate(90deg);
  }
  .back:hover {
    color: var(--accent);
  }
  .consolidate {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    margin-top: 10px;
  }
  h2 {
    margin: 0 0 8px;
    font-size: 13px;
  }
  .muted {
    margin: 0;
    color: var(--text-muted);
    font-size: 12.5px;
  }
  section {
    display: grid;
    gap: 8px;
  }
  .source {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 8px 16px;
    padding: 10px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .source.bad {
    border-color: color-mix(in srgb, var(--danger) 60%, var(--border));
  }
  .info {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px 12px;
    min-width: 0;
  }
  .info code {
    overflow-wrap: anywhere;
  }
  .info em {
    color: var(--warning);
    font-style: normal;
  }
  .state {
    padding: 1px 8px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--danger) 18%, transparent);
    color: var(--danger);
    font-size: 11px;
    font-weight: 700;
  }
  .state.ok {
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success);
  }
  .remap {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    padding-top: 8px;
    border-top: 1px dashed var(--border);
    font-size: 12.5px;
  }
  .remap :global(svg) {
    transform: rotate(-90deg);
  }
  .remap .actions {
    display: flex;
    gap: 6px;
    margin-left: auto;
  }
  .roots,
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 4px 2px 10px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 12px;
  }
  .chip button {
    display: flex;
    padding: 2px;
    background: none;
    border: 0;
    color: var(--text-dim);
    cursor: pointer;
  }
  .found {
    display: grid;
    gap: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .found-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    background: var(--surface-2);
    font-size: 12.5px;
  }
  .cand {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: start;
    gap: 10px;
    padding: 8px 12px;
    background: var(--surface-1);
    font-size: 12.5px;
    cursor: pointer;
  }
  .what {
    display: grid;
    min-width: 0;
  }
  .what code {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 11.5px;
  }
  .old {
    color: var(--text-dim);
    text-decoration: line-through;
  }
  .new {
    color: var(--text-muted);
  }
  .cand.off {
    cursor: default;
    opacity: 0.6;
  }
  .level {
    color: var(--success);
    font-size: 11.5px;
    white-space: nowrap;
  }
  .level.warn {
    color: var(--warning);
  }
</style>
