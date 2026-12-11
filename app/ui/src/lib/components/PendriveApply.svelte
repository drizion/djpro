<!-- Aplicar no Pendrive DJPro (spec §14.2.8, experimental): prévia, confirmação, resultado, backups
     e desfazer. Nada é gravado até o DJ clicar em "Aplicar no pendrive", depois de ver a prévia. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from './ui/Button.svelte';
  import PendriveDevices from './PendriveDevices.svelte';
  import { fmt, t, tError } from '../i18n';
  import {
    ipc,
    isIpcError,
    onPendriveEvents,
    type ApplyProgress,
    type ApplyStep,
    type JobProgress,
    type EjectResult,
    type PendriveApplied,
    type PendriveBackup,
    type PlanFailed,
    type PlanSummary,
    type TrashItem,
  } from '../ipc';
  import { toast } from '../stores/toast.svelte';

  let { mount, name, onclose, startAt = 'plan' }: { mount: string; name: string; onclose: () => void; startAt?: 'plan' | 'backups' } = $props();

  type Phase = 'planning' | 'preview' | 'applying' | 'done' | 'backups' | 'failed';
  // O componente nasce para um pendrive e uma etapa inicial; os valores iniciais bastam.
  /* svelte-ignore state_referenced_locally */
  let phase = $state<Phase>(startAt === 'backups' ? 'backups' : 'planning');
  let progress = $state<JobProgress | null>(null);
  // Andamento de cada etapa da gravação e a que está acontecendo agora.
  let steps = $state<Partial<Record<ApplyStep, ApplyProgress>>>({});
  let currentStep = $state<ApplyStep | null>(null);
  let summary = $state<PlanSummary | null>(null);
  let applied = $state<PendriveApplied | null>(null);
  let error = $state<PlanFailed | null>(null);
  let backups = $state<PendriveBackup[]>([]);
  let confirmDelete = $state<string | null>(null);
  let busy = $state(false);
  let trash = $state<TrashItem[]>([]);
  let trashOpen = $state(false);
  // Ejeção segura: o DJ só vê "pode retirar" depois que o sistema confirma que ejetou.
  let ejecting = $state(false);
  let eject = $state<EjectResult | null>(null);

  const fail = (e: unknown): void => toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');

  async function loadBackups(): Promise<void> {
    try {
      backups = await ipc.pendriveBackups(mount);
      trash = await ipc.pendriveTrashList(mount);
    } catch (e) {
      fail(e);
    }
  }

  async function bringBack(item: TrashItem): Promise<void> {
    busy = true;
    try {
      await ipc.pendriveTrashRestore(mount, item.stamp, item.path);
      toast(t('pda-trash-restored'));
      trash = await ipc.pendriveTrashList(mount);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    let off: (() => void) | undefined;
    void onPendriveEvents({
      progress: (p) => (progress = p),
      applyProgress: (p) => {
        steps[p.phase] = p;
        currentStep = p.phase;
      },
      plan: (p) => {
        summary = p;
        phase = 'preview';
      },
      applied: (a) => {
        applied = a;
        eject = null;
        phase = 'done';
        void loadBackups();
      },
      failed: (e) => {
        error = e;
        phase = 'failed';
      },
      canceled: onclose,
    }).then((fn) => (off = fn));
    if (startAt === 'plan') ipc.pendrivePlanStart(mount).catch((e) => {
      fail(e);
      onclose();
    });
    else void loadBackups();
    return () => off?.();
  });

  async function cancel(): Promise<void> {
    await ipc.pendriveCancel().catch(() => {});
    onclose();
  }

  async function apply(): Promise<void> {
    steps = {};
    currentStep = null;
    phase = 'applying';
    try {
      await ipc.pendriveApplyStart();
    } catch (e) {
      fail(e);
      phase = 'preview';
    }
  }

  async function ejectNow(): Promise<void> {
    ejecting = true;
    try {
      eject = await ipc.pendriveEject(mount);
    } catch (e) {
      fail(e);
    } finally {
      ejecting = false;
    }
  }

  async function undo(stamp: string): Promise<void> {
    busy = true;
    try {
      await ipc.pendriveRestore(mount, stamp);
      toast(t('pda-restored'));
      applied = null;
      phase = 'backups';
      await loadBackups();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  async function removeBackup(stamp: string): Promise<void> {
    try {
      await ipc.pendriveBackupDelete(mount, stamp);
      confirmDelete = null;
      await loadBackups();
    } catch (e) {
      fail(e);
    }
  }

  const stampText = (s: string): string => s.replace('T', ' ').replace(/-(\d\d)-(\d\d)$/, ':$1').slice(0, 16);
  // O mais antigo é o último da lista (do mais novo ao mais antigo).
  const oldest = $derived(backups.filter((b) => b.excess).slice(-1)[0]);
  const pct = $derived(progress?.total ? Math.round((progress.done / progress.total) * 100) : 0);

  // As três etapas de gravação mostradas ao DJ, na ordem do protótipo.
  const writeSteps = ['audio', 'library', 'analysis'] as const;
  const stepWidth = (s: ApplyProgress | undefined): number => {
    if (!s) return 0;
    if (s.total === 0) return 100;
    return Math.round((s.bytes_total > 0 ? s.bytes_done / s.bytes_total : s.done / s.total) * 100);
  };
  const stepDone = (s: ApplyProgress | undefined): boolean => !!s && s.done >= s.total;
  const duration = (seconds: number): string =>
    seconds < 60
      ? t('pda-time-seconds', { s: seconds })
      : t('pda-time-minutes', { m: Math.floor(seconds / 60), s: seconds % 60 });
  const kindKey = {
    new: 'pda-kind-new',
    updated: 'pda-kind-updated',
    trash: 'pda-kind-trash',
    conflict: 'pda-kind-conflict',
  } as const;
  const baseName = (p: string): string => p.slice(p.lastIndexOf('/') + 1);
  const trashBytes = $derived(trash.reduce((sum, i) => sum + i.size, 0));
  const trashDates = $derived(new Set(trash.map((i) => i.stamp.slice(0, 10))).size);
</script>

{#snippet stepsCard()}
  <section class="steps">
    {#each writeSteps as key (key)}
      {@const s = steps[key]}
      <div class="step">
        <div class="step-head">
          <span>{t(`pda-step-${key}`)}</span>
          <span class="num" class:ok={stepDone(s)}>
            {#if !s}
              <span class="dim">{t('pda-step-waiting')}</span>
            {:else if s.total === 0}
              <span class="dim">{t('pda-step-none')}</span>
            {:else if key === 'library' && stepDone(s)}
              {t('pda-step-written')}
            {:else if key === 'library'}
              <span class="dim">{fmt.bytes(s.bytes_done)} / {fmt.bytes(s.bytes_total)}</span>
            {:else if key === 'audio'}
              {t('pda-step-count-size', { done: s.done, total: s.total, size: fmt.bytes(s.bytes_total) })}
            {:else}
              {t('pda-step-count', { done: s.done, total: s.total })}
            {/if}
          </span>
        </div>
        <div class="bar"><i class:full={stepDone(s)} style:width="{stepWidth(s)}%"></i></div>
      </div>
    {/each}
  </section>
{/snippet}

<div class="wrap">
  <div class="head">
    <h2>{phase === 'done' ? t('pda-title-done') : phase === 'backups' ? t('pda-title-backups') : t('pda-title')}</h2>
    <span class="badge">{t('exp-badge')}</span>
    <span class="drive">{name}</span>
  </div>

  {#if phase === 'planning'}
    <p class="muted">{t('pda-planning')}</p>
    <div class="bar"><i style:width="{pct}%"></i></div>
    <p class="muted num">{progress ? `${progress.done} / ${progress.total ?? '…'}` : '…'}</p>
    <Button kind="outline" onclick={cancel}>{t('pd-warn-cancel')}</Button>
  {:else if phase === 'preview' && summary}
    <p class="muted">{t('pda-preview-hint')}</p>
    <div class="counts">
      <div><b class="num ok">{summary.added}</b><span>{t('pda-new')}</span></div>
      <div><b class="num up">{summary.replaced}</b><span>{t('pda-updated')}</span></div>
      <div><b class="num wn">{summary.trash}</b><span>{t('pda-trash')}</span></div>
      <div><b class="num dim">{summary.unchanged}</b><span>{t('pda-unchanged')}</span></div>
    </div>
    <div class="cols">
      <section class="rows">
        <div class="lbl">{t('pda-what-changes')}</div>
        {#each summary.rows as r (r.kind + r.path)}
          <div class="row">
            <span class="tag {r.kind}">{t(kindKey[r.kind])}</span>
            {#if r.kind === 'conflict'}
              <div class="conflict">
                <code>{r.wanted}</code>
                <span class="dim">{t('pda-conflict-note', { name: baseName(r.path) })}</span>
              </div>
            {:else}
              <code>{r.path}</code>
            {/if}
            <span class="num dim">{r.size ? fmt.bytes(r.size) : ''}</span>
          </div>
        {/each}
        {#if summary.more}<div class="row more">{t('pda-more', { count: summary.more })}</div>{/if}
      </section>
      <aside>
        <ul class="checks">
          <li><b>✓ {t('pda-ck-backup')}</b><span>{t('pda-ck-backup-hint')}</span></li>
          <li class:bad={!summary.fits}>
            <b>{summary.fits ? '✓' : '✕'} {t('pda-ck-fits')}</b>
            <span>{t('pda-ck-fits-hint', { used: fmt.bytes(summary.bytes), free: fmt.bytes(summary.free) })}</span>
          </li>
          <li><b>✓ {t('pda-ck-nothing')}</b><span>{t('pda-ck-nothing-hint')}</span></li>
          <li><b>✓ {t('pda-ck-undo')}</b><span>{t('pda-ck-undo-hint')}</span></li>
          {#if summary.external_changes}
            <li class="warn"><b>! {t('pda-ck-external')}</b><span>{t('pda-ck-external-hint')}</span></li>
          {/if}
          {#if summary.partition === 'gpt'}
            <li class="warn"><b>! {t('pda-ck-gpt')}</b><span>{t('pda-ck-gpt-hint')}</span></li>
          {/if}
          {#if summary.conflicts}
            <li class="warn"><b>! {t('pda-ck-conflicts', { count: summary.conflicts })}</b><span>{t('pda-ck-conflicts-hint')}</span></li>
          {/if}
          {#if summary.inPlace}
            <li><b>✓ {t('pda-ck-in-place', { count: summary.inPlace })}</b><span>{t('pda-ck-in-place-hint')}</span></li>
          {/if}
          {#if summary.limit_depth}
            <li class="warn"><b>! {t('pda-ck-limit-depth', { count: summary.limit_depth })}</b><span>{t('pda-ck-limit-depth-hint')}</span></li>
          {/if}
          {#if summary.limit_items}
            <li class="warn"><b>! {t('pda-ck-limit-items', { count: summary.limit_items })}</b><span>{t('pda-ck-limit-items-hint')}</span></li>
          {/if}
          {#if summary.reused}
            <li><b>✓ {t('pda-ck-cache', { count: summary.reused })}</b><span>{t('pda-ck-cache-hint')}</span></li>
          {/if}
          {#if summary.skipped}
            <li class="warn"><b>! {t('pda-ck-skipped', { count: summary.skipped })}</b><span>{t('pda-ck-skipped-hint')}</span></li>
          {/if}
        </ul>
        <PendriveDevices compat={summary.compat} filesystem={summary.filesystem} />
        <p class="note">{t('pda-before')}</p>
        <p class="note">{t('pda-rekordbox-note')}</p>
        <div class="actions">
          <Button kind="outline" onclick={onclose}>{t('pd-warn-cancel')}</Button>
          <Button kind="primary" disabled={!summary.fits || (summary.added + summary.replaced + summary.trash === 0)} onclick={apply}>
            {t('pda-apply')}
          </Button>
        </div>
      </aside>
    </div>
  {:else if phase === 'applying'}
    <p class="muted">
      {currentStep === 'backup' || currentStep === 'trash' || currentStep === 'flush' || currentStep === 'verify'
        ? t(`pda-step-${currentStep}`)
        : t('pda-applying')}
    </p>
    {@render stepsCard()}
    <p class="muted">{t('pda-dont-remove')}</p>
  {:else if phase === 'failed' && error}
    <div class="error">
      <b>{tError(error.code)}</b>
      {#if error.items.length}
        <p class="muted">{t('pda-failed-items')}</p>
        <ul>{#each error.items.slice(0, 20) as i (i)}<li><code>{i}</code></li>{/each}</ul>
      {/if}
    </div>
    <Button kind="outline" onclick={onclose}>{t('pda-back')}</Button>
  {:else}
    {#if phase === 'done' && applied}
      <section class="done">
        <b>✓ {t('pda-done-title', { name })}</b>
        <span class="muted">{t('pda-done-detail', { time: duration(applied.seconds) })}</span>
        <div class="counts">
          <div><b class="num ok">{applied.added}</b><span>{t('pda-new')}</span></div>
          <div><b class="num up">{applied.replaced}</b><span>{t('pda-updated')}</span></div>
          <div><b class="num wn">{applied.trashed}</b><span>{t('pda-trash')}</span></div>
        </div>
        <p class="muted">{t('pda-eject')}</p>
      </section>
      {#if eject?.status === 'ejected'}
        <section class="removable">
          <b>✓ {t('pda-can-remove')}</b>
          <span class="muted">{t('pda-can-remove-hint')}</span>
        </section>
      {:else}
        <section class="wait">
          <b>! {t('pda-dont-remove-yet')}</b>
          <span class="muted">{t('pda-dont-remove-yet-hint')}</span>
          {#if eject?.status === 'unsupported'}
            <span class="muted">{t('pda-eject-unsupported')}</span>
          {:else if eject?.status === 'failed'}
            <span class="muted">{t('pda-eject-failed')}{eject.detail ? ` (${eject.detail})` : ''}</span>
          {/if}
          <div class="actions left">
            <Button kind="primary" disabled={ejecting} onclick={ejectNow}>
              {ejecting ? t('pda-ejecting') : eject?.status === 'failed' ? t('pda-eject-retry') : t('pda-eject-button')}
            </Button>
          </div>
        </section>
      {/if}
      {@render stepsCard()}
    {/if}
    <section class="backups">
      <div class="lbl">{t('pda-backups')}</div>
      {#each backups as b, n (b.stamp)}
        <div class="bk">
          <i class:first={n === 0}></i>
          <span><b>{stampText(b.stamp)}</b></span>
          <span class="num dim">{fmt.bytes(b.bytes)}</span>
          <span class="num dim">{t('pda-items', { count: b.items })}</span>
          <Button kind="outline" disabled={busy} onclick={() => undo(b.stamp)}>{t('pda-restore')}</Button>
        </div>
      {:else}
        <p class="muted">{t('pda-no-backups')}</p>
      {/each}
    </section>
    {#if oldest}
      <section class="excess">
        <b>{t('pda-excess-title')}</b>
        <p class="muted">{t('pda-excess-text', { stamp: stampText(oldest.stamp), size: fmt.bytes(oldest.bytes) })}</p>
        {#if confirmDelete === oldest.stamp}
          <p class="note">{t('pda-excess-confirm')}</p>
          <div class="actions left">
            <Button kind="outline" onclick={() => (confirmDelete = null)}>{t('pda-keep')}</Button>
            <Button kind="outline" onclick={() => removeBackup(oldest.stamp)}>{t('pda-delete-yes')}</Button>
          </div>
        {:else}
          <div class="actions left">
            <Button kind="outline" onclick={() => (confirmDelete = null)}>{t('pda-keep')}</Button>
            <Button kind="outline" onclick={() => (confirmDelete = oldest.stamp)}>{t('pda-delete-oldest')}</Button>
          </div>
        {/if}
      </section>
    {/if}
    <section class="trashbox">
      <div class="trash-head">
        <div>
          <div class="lbl">{t('pda-trash-title')}</div>
          <div class="trash-sum">
            <code>.djpro/trash/</code>
            <span class="muted">
              {#if trash.length}
                {t('pda-trash-summary', { count: trash.length, size: fmt.bytes(trashBytes), dates: trashDates })}
              {:else}
                {t('pda-trash-empty')}
              {/if}
            </span>
          </div>
          <p class="muted small">{t('pda-trash-hint')}</p>
        </div>
        {#if trash.length}
          <Button kind="outline" onclick={() => (trashOpen = !trashOpen)}>
            {trashOpen ? t('pda-trash-hide') : t('pda-trash-open')}
          </Button>
        {/if}
      </div>
      {#if trashOpen}
        {#each trash as item (item.stamp + item.path)}
          <div class="tr">
            <span class="num dim">{stampText(item.stamp)}</span>
            <code>{item.path}</code>
            <span class="num dim">{fmt.bytes(item.size)}</span>
            <Button kind="outline" disabled={busy} onclick={() => bringBack(item)}>{t('pda-trash-restore')}</Button>
          </div>
        {/each}
        <p class="muted small">{t('pda-trash-note')}</p>
      {/if}
    </section>
    <Button kind="outline" onclick={onclose}>{t('pda-back')}</Button>
  {/if}
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 1100px;
  }
  .wrap > :global(button) {
    align-self: flex-start;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 18px;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 8px;
    border: 1px solid color-mix(in srgb, var(--warning) 50%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--warning) 14%, transparent);
    color: var(--warning);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.6px;
    text-transform: uppercase;
  }
  .drive {
    margin-left: auto;
    padding: 4px 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-1);
    font-size: 12px;
  }
  .muted {
    margin: 0;
    color: var(--text-muted);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .dim {
    color: var(--text-dim);
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.15s;
  }
  .bar i.full {
    background: var(--success);
  }
  .steps {
    display: flex;
    flex-direction: column;
    padding: 4px 20px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .step {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 0;
    font-size: 12.5px;
  }
  .step + .step {
    border-top: 1px solid var(--border);
  }
  .step-head {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  .counts {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
  }
  .counts div {
    display: flex;
    flex-direction: column;
    padding: 12px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .counts b {
    font-size: 22px;
  }
  .ok {
    color: var(--success);
  }
  .up {
    color: var(--accent);
  }
  .wn {
    color: var(--warning);
  }
  .cols {
    display: flex;
    gap: 20px;
    align-items: flex-start;
  }
  .rows {
    flex: 1;
    min-width: 0;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    overflow: hidden;
  }
  .lbl {
    padding: 12px 16px 8px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .row {
    display: grid;
    grid-template-columns: 96px 1fr 80px;
    align-items: center;
    gap: 12px;
    padding: 7px 16px;
    border-top: 1px solid var(--border);
    font-size: 12px;
  }
  .row code {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font: 11.5px var(--font-mono);
  }
  .row.more {
    display: block;
    color: var(--text-dim);
  }
  .tag {
    justify-self: start;
    padding: 2px 8px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
  }
  .tag.new {
    background: color-mix(in srgb, var(--success) 16%, transparent);
    color: var(--success);
  }
  .tag.updated {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent);
  }
  .tag.trash {
    background: color-mix(in srgb, var(--warning) 16%, transparent);
    color: var(--warning);
  }
  .tag.conflict {
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger);
  }
  .conflict {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .conflict span {
    font-size: 11.5px;
  }
  aside {
    width: 390px;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .checks {
    margin: 0;
    padding: 4px 16px;
    list-style: none;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    font-size: 12.5px;
  }
  .checks li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
  }
  .checks li:last-child {
    border-bottom: 0;
  }
  .checks span {
    color: var(--text-dim);
  }
  .checks .bad b {
    color: var(--danger);
  }
  .checks .warn b {
    color: var(--warning);
  }
  .note {
    margin: 0;
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--warning) 45%, transparent);
    border-radius: 10px;
    background: color-mix(in srgb, var(--warning) 7%, transparent);
    color: var(--text-muted);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
  }
  .actions.left {
    justify-content: flex-start;
  }
  .done,
  .backups,
  .excess,
  .wait,
  .error {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 18px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    font-size: 13px;
  }
  .done {
    border-color: color-mix(in srgb, var(--success) 50%, transparent);
    background: color-mix(in srgb, var(--success) 5%, var(--surface-1));
  }
  .excess,
  .wait {
    border-color: color-mix(in srgb, var(--warning) 50%, transparent);
  }
  .wait b {
    color: var(--warning);
  }
  .removable {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 18px;
    border: 1px solid color-mix(in srgb, var(--success) 50%, transparent);
    border-radius: 12px;
    background: color-mix(in srgb, var(--success) 8%, var(--surface-1));
    font-size: 13px;
  }
  .removable b {
    color: var(--success);
  }
  .error {
    border-color: color-mix(in srgb, var(--danger) 50%, transparent);
  }
  .backups {
    padding: 0;
    gap: 0;
  }
  .bk {
    display: grid;
    grid-template-columns: 14px 1fr 90px 90px auto;
    align-items: center;
    gap: 14px;
    padding: 10px 16px;
    border-top: 1px solid var(--border);
    font-size: 12.5px;
  }
  .bk i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-dim);
  }
  .bk i.first {
    background: var(--success);
  }
  .backups p {
    padding: 0 16px 14px;
  }
  .trashbox {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 18px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    font-size: 13px;
  }
  .trash-head {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .trash-head > div {
    flex: 1;
    min-width: 0;
  }
  .trash-sum {
    display: flex;
    gap: 8px;
    margin-top: 6px;
  }
  .small {
    font-size: 12px;
    margin: 4px 0 0;
  }
  .tr {
    display: grid;
    grid-template-columns: 120px 1fr 80px auto;
    align-items: center;
    gap: 14px;
    padding: 8px 0;
    border-top: 1px solid var(--border);
    font-size: 12.5px;
  }
  .tr code {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font: 11.5px var(--font-mono);
  }
</style>
