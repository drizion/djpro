<!-- Central de duplicatas (spec §7.5): grupos por nível, escolha de qual manter, resolver
     (cópias vão para a lixeira, com desfazer) e ignorar grupo. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import ABCompare from '../components/ABCompare.svelte';
  import Button from '../components/ui/Button.svelte';
  import { fmt, t, tError } from '../i18n';
  import { open } from '@tauri-apps/plugin-dialog';
  import { ipc, isIpcError, onDuplicatesEvents, onSignatureEvents, type DupBulkDone, type DupGroup, type Duplicates, type FolderCheck, type SignatureStatus } from '../ipc';
  import { enqueue, isBusy } from '../stores/jobs.svelte';
  import { cachedDuplicates, storeDuplicates } from '../stores/duplicatesCache';
  import { refreshSidebar } from '../stores/library.svelte';
  import { toast } from '../stores/toast.svelte';

  // Com resultado guardado a tela já abre cheia e a busca só confere em segundo plano.
  let data = $state<Duplicates | null>(null);
  let loading = $state(true);
  /** Conferindo em segundo plano com a lista anterior na tela. */
  let refreshing = $state(false);
  /** Faixa escolhida para manter, por grupo (a sugerida da regra até o usuário trocar). */
  let chosen = $state<Record<string, number>>({});
  /** Grupo esperando confirmação de "Resolver". */
  let confirming = $state<string | null>(null);
  let busy = $state<string | null>(null);
  /** Grupo com o comparador A/B aberto (um por vez). */
  let comparing = $state<string | null>(null);

  /** "Aplicar todas": confirmação, andamento e resultado da resolução em massa. */
  let autoConfirm = $state(false);
  let autoLive = $state<{ done: number; total: number; stage: string } | null>(null);
  let autoDone = $state<DupBulkDone | null>(null);
  /** Qual processo em massa está no cartão: aplicar áudio igual ou converter para MP3 320. */
  let autoKind = $state<'apply' | 'convert'>('apply');
  /** "Converter para MP3 320": confirmação do lote inteiro ou de um grupo. */
  let convertAllConfirm = $state(false);
  let convertConfirming = $state<string | null>(null);
  const convertible = $derived(data?.groups.filter((g) => g.convertible) ?? []);
  const convertFiles = $derived(convertible.reduce((n, g) => n + g.members.length, 0));

  async function convertGroups(groups: DupGroup[]): Promise<void> {
    autoKind = 'convert';
    convertAllConfirm = false;
    convertConfirming = null;
    autoDone = null;
    try {
      await enqueue('duplicates', async () => {
        autoLive = { done: 0, total: 0, stage: 'dup-bulk-search' };
        try {
          // A faixa marcada na tela é a origem do áudio; sem marca, a de melhor qualidade.
          await ipc.duplicatesConvertStart(groups.map((g) => ({ key: g.key, source: chosen[g.key] ?? null })));
        } catch (e) {
          autoLive = null;
          throw e;
        }
      });
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }

  async function applyAll(): Promise<void> {
    autoKind = 'apply';
    autoConfirm = false;
    autoDone = null;
    try {
      // Fila de processos pesados (spec §13.6): começa já ou quando o anterior terminar.
      await enqueue('duplicates', async () => {
        autoLive = { done: 0, total: 0, stage: 'dup-bulk-search' };
        try {
          // O que o usuário marcou para manter vale também dentro dos grupos automáticos.
          await ipc.duplicatesApplyAuto(Object.values(chosen));
        } catch (e) {
          autoLive = null;
          throw e;
        }
      });
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }

  async function load(): Promise<void> {
    if (data === null) loading = true;
    else refreshing = true;
    try {
      const next = await ipc.duplicatesList();
      // Igual ao que já está na tela: não mexe, para a lista não piscar nem pular.
      if (storeDuplicates(next)) data = next;
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    } finally {
      loading = false;
      refreshing = false;
    }
  }
  let check = $state<FolderCheck | null>(null);
  let checkPath = $state('');

  async function verifyFolder(): Promise<void> {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir !== 'string') return;
    checkPath = dir;
    check = null;
    try {
      check = await ipc.folderCheck(dir);
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }

  let sig = $state<SignatureStatus | null>(null);
  let sigLive = $state<{ done: number; total: number } | null>(null);

  async function refreshSig(): Promise<void> {
    try {
      sig = await ipc.signatureStatus();
    } catch {
      /* sem backend: o banner só não aparece */
    }
  }

  async function analyze(): Promise<void> {
    if (isBusy('signature')) return;
    try {
      // Fila de processos pesados: começa já ou quando o anterior terminar.
      await enqueue('signature', async () => {
        sigLive = { done: sig?.done ?? 0, total: sig?.total ?? 0 };
        try {
          await ipc.signatureStart();
        } catch (e) {
          sigLive = null;
          throw e;
        }
      });
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }

  onMount(() => {
    // Resultado guardado: a tela abre cheia e `load` só confere por baixo.
    data = cachedDuplicates();
    if (data) loading = false;
    void load();
    void refreshSig();
    let off: (() => void) | undefined;
    let offAuto: (() => void) | undefined;
    void onDuplicatesEvents({
      progress: (p) => (autoLive = { done: p.done, total: p.total ?? 0, stage: p.stage_key }),
      done: async (d) => {
        autoLive = null;
        autoDone = d;
        chosen = {};
        await Promise.all([load(), refreshSidebar()]);
      },
      failed: (e) => {
        autoLive = null;
        toast(tError(e.code), 'error');
      },
    }).then((u) => (offAuto = u));
    void onSignatureEvents({
      progress: (p) => (sigLive = { done: p.done, total: p.total ?? 0 }),
      done: async () => {
        sigLive = null;
        await Promise.all([refreshSig(), load()]);
      },
      failed: (e) => {
        sigLive = null;
        toast(tError(e.code), 'error');
      },
    }).then((u) => (off = u));
    return () => {
      off?.();
      offAuto?.();
    };
  });

  const sigPending = $derived(sig ? sig.total - sig.done : 0);

  const keepOf = (g: DupGroup): number => chosen[g.key] ?? g.members.find((m) => m.keep)?.id ?? g.members[0]!.id;

  function quality(m: DupGroup['members'][number]): string {
    return m.format.toUpperCase() + (m.format === 'mp3' && m.bitrate ? ` ${m.bitrate}` : '');
  }

  async function resolve(g: DupGroup): Promise<void> {
    busy = g.key;
    confirming = null;
    try {
      const r = await ipc.duplicatesResolve(g.key, keepOf(g));
      if (r.trashed) toast(t('dup-resolved', { count: r.trashed }), 'info');
      const changed = r.failed.filter((f) => f.code === 'changed').length;
      const other = r.failed.length - changed;
      if (changed) toast(t('dup-changed', { count: changed }), 'info');
      if (other) toast(t('dup-failed', { count: other }), 'error');
      await Promise.all([load(), refreshSidebar()]);
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
      // Falhou (ex.: o arquivo foi apagado à mão): atualiza a lista para tirar o que sumiu.
      await Promise.all([load(), refreshSidebar()]);
    } finally {
      busy = null;
    }
  }

  async function ignore(g: DupGroup): Promise<void> {
    await ipc.duplicatesIgnore(g.key);
    toast(t('dup-ignored'), 'info', {
      label: t('action-undo'),
      run: async () => {
        await ipc.duplicatesUnignore(g.key);
        await load();
      },
    });
    await load();
  }
</script>

<AppShell active="duplicates">
  <div class="page">
    <header>
      <h1>{t('dup-title')}</h1>
      {#if data && data.groups.length}
        <span class="sum">
          {t('dup-summary', { groups: data.groups.length, files: data.files, size: fmt.bytes(data.recoverable_bytes) })}
        </span>
      {/if}
    </header>

    <div class="check">
      <div>
        <strong>{t('chk-title')}</strong>
        <span class="muted">{t('chk-explain')}</span>
      </div>
      <Button kind="outline" icon="folder" onclick={verifyFolder}>{t('chk-button')}</Button>
    </div>
    {#if check}
      <div class="check-result">
        <code class="path">{checkPath}</code>
        <p class="num">{t('chk-summary', { total: check.total, known: check.known, better: check.better, fresh: check.new })}</p>
        {#if check.same_or_worse}<p class="muted">{t('chk-worse', { count: check.same_or_worse })}</p>{/if}
        <p class="muted">{t('chk-new-size', { size: fmt.bytes(check.bytes_new) })}</p>
        <ul>
          {#each check.samples as s (s.name + s.verdict)}
            <li class={s.verdict}><span>{t(`chk-verdict-${s.verdict}`)}</span> {s.name}</li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if sigLive || sigPending > 0}
      <div class="sig">
        <div>
          <strong>{t('dup-sig-title')}</strong>
          <span>{sigLive ? t('dup-sig-progress', sigLive) : t('dup-sig-explain')}</span>
          {#if sigLive && sigLive.total}
            <progress max={sigLive.total} value={sigLive.done}></progress>
          {/if}
        </div>
        {#if sigLive}
          <Button kind="ghost" onclick={() => ipc.signatureCancel()}>{t('dup-sig-cancel')}</Button>
        {:else}
          <Button kind="outline" disabled={isBusy('signature')} onclick={analyze}>{t('dup-sig-start')}</Button>
        {/if}
      </div>
    {/if}

    {#if autoLive || autoDone || (data && data.auto.groups > 0)}
      <div class="auto">
        <div class="auto-text">
          <strong>{autoLive || autoDone ? t(autoKind === 'convert' ? 'dup-convert-title' : 'dup-auto-title') : t('dup-auto-title')}</strong>
          {#if autoLive}
            <span>{t(autoLive.stage)}{autoLive.total ? ' · ' + t('dup-bulk-progress', { done: autoLive.done, total: autoLive.total }) : ''}</span>
            <progress max={autoLive.total || undefined} value={autoLive.total ? autoLive.done : undefined}></progress>
          {:else if autoDone}
            {#if autoDone.converted > 0}
              <span class="num">{t('dup-convert-done', { converted: autoDone.converted, count: autoDone.trashed })}</span>
            {:else}
              <span class="num">{t('dup-bulk-done', { count: autoDone.trashed, size: fmt.bytes(autoDone.bytes_freed) })}</span>
            {/if}
            {#if autoDone.canceled}<span class="muted">{t('dup-bulk-canceled')}</span>{/if}
            {#if autoDone.skipped.some((x) => x.reason !== 'keep-corrupt' && x.reason !== 'nothing-to-trash')}
              <span class="warn">{t('dup-convert-skipped', { count: autoDone.skipped.filter((x) => x.reason !== 'keep-corrupt' && x.reason !== 'nothing-to-trash').length })}</span>
            {/if}
            {#if autoDone.skipped.some((x) => x.reason === 'keep-corrupt')}
              <span class="warn">{t('dup-bulk-skipped', { count: autoDone.skipped.filter((x) => x.reason === 'keep-corrupt').length })}</span>
            {/if}
            {#if autoDone.failed.length}<span class="warn">{t('dup-bulk-failed', { count: autoDone.failed.length })}</span>{/if}
          {:else if data}
            <span class="num">{t('dup-auto-summary', { groups: data.auto.groups, files: data.auto.files, size: fmt.bytes(data.auto.bytes) })}</span>
            <span class="muted">{t('dup-auto-explain')}</span>
            {#if autoConfirm}<em>{t('dup-auto-confirm-note')}</em>{/if}
          {/if}
        </div>
        {#if autoLive}
          <Button kind="ghost" onclick={() => ipc.duplicatesApplyCancel()}>{t('dup-auto-cancel')}</Button>
        {:else if autoConfirm && data}
          <Button kind="ghost" onclick={() => (autoConfirm = false)}>{t('genres-cancel')}</Button>
          <Button kind="primary" onclick={applyAll}>{t('dup-auto-confirm', { files: data.auto.files })}</Button>
        {:else if data && data.auto.groups > 0}
          <Button kind="primary" disabled={busy !== null || isBusy('duplicates')} onclick={() => (autoConfirm = true)}>{t('dup-auto-button')}</Button>
        {/if}
      </div>
    {/if}

    {#if !autoLive && !autoDone && convertible.length > 0}
      <div class="auto convert">
        <div class="auto-text">
          <strong>{t('dup-convert-title')}</strong>
          <span class="num">{t('dup-convert-summary', { groups: convertible.length, files: convertFiles })}</span>
          <span class="muted">{t('dup-convert-explain')}</span>
          {#if convertAllConfirm}<em>{t('dup-convert-confirm-note')}</em>{/if}
        </div>
        {#if convertAllConfirm}
          <Button kind="ghost" onclick={() => (convertAllConfirm = false)}>{t('genres-cancel')}</Button>
          <Button kind="primary" onclick={() => convertGroups(convertible)}>
            {t('dup-convert-confirm-all', { groups: convertible.length, files: convertFiles })}
          </Button>
        {:else}
          <Button kind="primary" disabled={busy !== null || isBusy('duplicates')} onclick={() => (convertAllConfirm = true)}>
            {t('dup-convert-button')}
          </Button>
        {/if}
      </div>
    {/if}

    {#if refreshing}
      <span class="refreshing" role="status">{t('dup-refreshing')}</span>
    {/if}

    {#if loading && !data}
      <p class="msg">{t('dup-scanning')}</p>
    {:else if data && !data.groups.length}
      <p class="msg">{t('dup-empty')}</p>
    {:else if data}
      <div class="groups">
        {#each data.groups as g (g.key)}
          <section class="group">
            <div class="ghead">
              <span class="badge {g.level}">{t(`dup-level-${g.level}`)}</span>
              <strong>{g.members[0]?.artist ?? ''}{g.members[0]?.artist && g.members[0]?.title ? ' · ' : ''}{g.members[0]?.title ?? g.members[0]?.rel_path}</strong>
              <span class="size num">{fmt.bytes(g.recoverable_bytes)}</span>
            </div>
            <p class="hint">{t(`dup-hint-${g.level}`)}</p>
            <div class="rows" role="radiogroup" aria-label={t('dup-keep')}>
              {#each g.members as m (m.id)}
                {@const kept = keepOf(g) === m.id}
                <label class="row" class:kept>
                  <input type="radio" name={g.key} checked={kept} onchange={() => (chosen[g.key] = m.id)} />
                  <span class="path" title="{m.source}/{m.rel_path}">
                    <span class="src">{m.source}</span>/{m.rel_path}
                  </span>
                  <span class="num fmt">{quality(m)}</span>
                  <span class="num size">{fmt.bytes(m.file_size)}</span>
                  <span class="stars">{'★'.repeat(m.rating) || '—'}</span>
                  <span class="genre">{m.genre ?? '—'}</span>
                  <span class="verdict" class:keep={kept}>{kept ? t('dup-keep') : t('dup-trash')}</span>
                </label>
              {/each}
            </div>
            {#if comparing === g.key}
              <ABCompare members={g.members} {quality} onclose={() => (comparing = null)} />
            {/if}
            <footer>
              {#if confirming === g.key}
                <span class="confirm">
                  {t('dup-confirm', { count: g.members.length - 1 })}
                  <em>{t('dup-confirm-note')}</em>
                </span>
                <Button kind="ghost" onclick={() => (confirming = null)}>{t('genres-cancel')}</Button>
                <Button kind="primary" disabled={busy === g.key} onclick={() => resolve(g)}>{t('genres-confirm')}</Button>
              {:else if convertConfirming === g.key}
                <span class="confirm">
                  {t('dup-convert-confirm-one', { format: quality(g.members.find((m) => m.id === keepOf(g)) ?? g.members[0]!), count: g.members.length })}
                  <em>{t('dup-convert-confirm-note')}</em>
                </span>
                <Button kind="ghost" onclick={() => (convertConfirming = null)}>{t('genres-cancel')}</Button>
                <Button kind="primary" disabled={busy !== null || isBusy('duplicates')} onclick={() => convertGroups([g])}>{t('genres-confirm')}</Button>
              {:else}
                {#if comparing !== g.key}
                  <Button kind="ghost" icon="play" onclick={() => (comparing = g.key)}>{t('ab-open')}</Button>
                {/if}
                <span class="spacer"></span>
                <Button kind="ghost" onclick={() => ignore(g)}>{t('dup-ignore')}</Button>
                {#if g.convertible}
                  <Button kind="outline" disabled={busy !== null || isBusy('duplicates')} onclick={() => (convertConfirming = g.key)}>{t('dup-convert-one')}</Button>
                {/if}
                <Button kind="outline" disabled={busy !== null} onclick={() => (confirming = g.key)}>{t('dup-resolve')}</Button>
              {/if}
            </footer>
          </section>
        {/each}
      </div>
    {/if}
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px;
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 16px;
    margin-bottom: 16px;
  }
  h1 {
    margin: 0;
    font-size: 18px;
  }
  .sum {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .check,
  .check-result {
    max-width: 1100px;
    margin-bottom: 16px;
    padding: 12px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 12.5px;
  }
  .check {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .check div {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .check-result p {
    margin: 6px 0 0;
  }
  .check-result ul {
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
    font-family: var(--font-mono);
    font-size: 11.5px;
  }
  .check-result li span {
    display: inline-block;
    min-width: 110px;
    font-family: var(--font-ui);
    font-weight: 600;
  }
  .check-result .known span {
    color: var(--text-dim);
  }
  .check-result .better span {
    color: var(--warning);
  }
  .check-result .new span {
    color: var(--success);
  }
  .sig {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    max-width: 1100px;
    margin-bottom: 16px;
    padding: 12px 16px;
    background: var(--surface-1);
    border: 1px dashed var(--border);
    border-radius: 10px;
    font-size: 12.5px;
  }
  .sig div {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
  }
  .sig span {
    color: var(--text-muted);
  }
  .auto {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    max-width: 1100px;
    margin-bottom: 16px;
    padding: 12px 16px;
    background: var(--surface-1);
    border: 1px solid var(--accent);
    border-radius: 10px;
    font-size: 12.5px;
  }
  .auto-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
  }
  .auto-text .muted,
  .auto-text em {
    color: var(--text-muted);
    font-style: normal;
  }
  .auto-text .warn {
    color: var(--warning);
  }
  .auto.convert {
    border-color: var(--success);
  }
  .auto progress {
    width: 100%;
    height: 6px;
    accent-color: var(--accent);
  }
  .sig progress {
    width: 100%;
    height: 6px;
    accent-color: var(--accent);
  }
  .badge.same-audio {
    background: color-mix(in srgb, var(--warning) 22%, transparent);
    color: var(--warning);
  }
  .badge.same-song {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    color: var(--accent);
  }
  /* Fixo no canto: avisar que está conferindo não empurra a lista. */
  .refreshing {
    position: fixed;
    right: 20px;
    bottom: 16px;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    color: var(--text-dim);
    font-size: 12px;
    pointer-events: none;
  }
  .msg {
    margin: 80px 0;
    text-align: center;
    color: var(--text-dim);
  }
  .groups {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 1100px;
  }
  .group {
    padding: 14px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .ghead {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .badge {
    padding: 2px 8px;
    border-radius: 4px;
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }
  .badge.identical {
    background: color-mix(in srgb, var(--danger) 20%, transparent);
    color: var(--danger);
  }
  .badge.version {
    background: color-mix(in srgb, var(--text-dim) 25%, transparent);
    color: var(--text-muted);
  }
  .ghead .size {
    margin-left: auto;
    color: var(--text-muted);
    font-size: 12px;
  }
  .hint {
    margin: 6px 0 10px;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .rows {
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .row {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) 70px 80px 60px 110px 70px;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    font-size: 12px;
    border-top: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
    cursor: pointer;
  }
  .row:first-child {
    border-top: 0;
  }
  .row.kept {
    background: color-mix(in srgb, var(--success) 8%, transparent);
  }
  .row input {
    accent-color: var(--accent);
  }
  .path {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-family: var(--font-mono);
    font-size: 11.5px;
  }
  .src {
    color: var(--text-dim);
  }
  .stars {
    color: var(--warning);
  }
  .genre {
    color: var(--text-muted);
  }
  .verdict {
    text-align: right;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .verdict.keep {
    color: var(--success);
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 10px;
  }
  .spacer {
    flex: 1;
  }
  .confirm {
    margin-right: auto;
    font-size: 12px;
  }
  .confirm em {
    margin-left: 8px;
    font-style: normal;
    color: var(--text-dim);
  }
</style>
