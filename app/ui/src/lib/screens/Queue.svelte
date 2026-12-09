<!-- Fila de processos: tudo o que roda em segundo plano, de qualquer tela. A lista vem do store
     `jobs` (ouve os eventos do backend desde a abertura do app), então nada some ao trocar de tela. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon, { type IconName } from '../components/ui/Icon.svelte';
  import { fmt, t, tError } from '../i18n';
  import {
    canCancel,
    cancelJob,
    cancelQueued,
    clearFinished,
    dismissJob,
    formatDuration,
    fraction,
    jobName,
    jobScreen,
    jobs,
    type Job,
    type JobKind,
  } from '../stores/jobs.svelte';
  import { go } from '../stores/router.svelte';

  const ICONS: Record<JobKind, IconName> = {
    scan: 'search',
    bpm: 'waveform',
    key: 'music',
    energy: 'sparkle',
    signature: 'dup',
    duplicates: 'dup',
    convert: 'convert',
    export: 'export',
    tags: 'pencil',
    artwork: 'image',
    'pendrive-plan': 'plug',
    'pendrive-apply': 'plug',
  };

  /** Relógio do tempo decorrido: só anda enquanto a tela está aberta. */
  let now = $state(Date.now());
  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  const active = $derived(jobs.list.filter((j) => j.status === 'running').sort((a, b) => a.startedAt - b.startedAt));
  const waiting = $derived(jobs.list.filter((j) => j.status === 'queued').sort((a, b) => a.id - b.id));
  const finished = $derived(
    jobs.list.filter((j) => j.status !== 'running' && j.status !== 'queued').sort((a, b) => (b.endedAt ?? 0) - (a.endedAt ?? 0)),
  );

  function percent(job: Job): number | null {
    const f = fraction(job);
    return f === null ? null : Math.round(f * 100);
  }

  function tookText(job: Job): string {
    return t('queue-took', { time: formatDuration((job.endedAt ?? now) - job.startedAt) });
  }

  function statusKey(job: Job): string {
    return job.status === 'done' ? 'queue-status-done' : job.status === 'canceled' ? 'queue-status-canceled' : 'queue-status-failed';
  }
</script>

<AppShell active="queue">
  <div class="page">
    <header class="head">
      <div>
        <h1>{t('queue-title')}</h1>
        <p class="muted">{t('queue-subtitle')}</p>
      </div>
      {#if finished.length > 0}
        <Button kind="outline" icon="trash" onclick={clearFinished}>{t('queue-clear')}</Button>
      {/if}
    </header>

    {#if active.length === 0 && waiting.length === 0 && finished.length === 0}
      <div class="empty" data-testid="queue-empty">
        <Icon name="activity" size={36} />
        <strong>{t('queue-empty-title')}</strong>
        <span class="muted">{t('queue-empty-hint')}</span>
      </div>
    {:else}
      <section>
        <h2>{t('queue-section-running')} <span class="count num">{active.length}</span></h2>
        {#if active.length === 0}
          <p class="muted none">{t('queue-running-none')}</p>
        {/if}
        <ul>
          {#each active as job (job.id)}
            {@const pct = percent(job)}
            <li class="job running" data-kind={job.kind}>
              <span class="ico"><Icon name={ICONS[job.kind]} /></span>
              <div class="body">
                <div class="line">
                  <strong>{t(jobName(job.kind))}</strong>
                  <span class="muted num">{formatDuration(now - job.startedAt)}</span>
                </div>
                <div class="sub muted">
                  {#if job.stage}{t(job.stage.key, job.stage.args)}{/if}
                  {#if job.detail}<span class="file">{job.detail}</span>{/if}
                </div>
                <div class="bar">
                  {#if pct === null}
                    <progress></progress>
                  {:else}
                    <progress max="100" value={pct}></progress>
                  {/if}
                  <span class="muted num">
                    {#if job.total !== null && job.total > 0}
                      {t('queue-count', { done: fmt.number(job.done), total: fmt.number(job.total) })} · {pct}%
                    {:else}
                      {t('queue-count-open', { done: fmt.number(job.done) })}
                    {/if}
                  </span>
                </div>
              </div>
              <div class="acts">
                <Button kind="ghost" onclick={() => go(jobScreen(job.kind))}>{t('queue-open')}</Button>
                {#if canCancel(job.kind)}
                  <Button kind="outline" icon="x" disabled={job.canceling} onclick={() => void cancelJob(job.kind)}>
                    {job.canceling ? t('queue-canceling') : t('queue-cancel')}
                  </Button>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      </section>

      {#if waiting.length > 0}
        <section data-testid="queue-waiting">
          <h2>{t('queue-section-queued')} <span class="count num">{waiting.length}</span></h2>
          <p class="muted none">{t('queue-queued-hint')}</p>
          <ul>
            {#each waiting as job, i (job.id)}
              <li class="job queued" data-kind={job.kind}>
                <span class="ico"><Icon name={ICONS[job.kind]} /></span>
                <div class="body">
                  <div class="line">
                    <strong>{t(jobName(job.kind))}</strong>
                    <span class="muted num">{t('queue-position', { position: i + 1 })}</span>
                  </div>
                  <div class="sub muted">{t('queue-status-queued')}</div>
                </div>
                <div class="acts">
                  <Button kind="outline" icon="x" onclick={() => cancelQueued(job.id)}>{t('queue-cancel')}</Button>
                </div>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if finished.length > 0}
        <section>
          <h2>{t('queue-section-finished')} <span class="count num">{finished.length}</span></h2>
          <ul>
            {#each finished as job (job.id)}
              <li class="job {job.status}" data-kind={job.kind}>
                <span class="ico"><Icon name={ICONS[job.kind]} /></span>
                <div class="body">
                  <div class="line">
                    <strong>{t(jobName(job.kind))}</strong>
                    <span class="badge {job.status}">
                      <Icon name={job.status === 'done' ? 'check' : job.status === 'canceled' ? 'minus' : 'alert'} size={13} />
                      {t(statusKey(job))}
                    </span>
                    <span class="muted num">{tookText(job)}</span>
                  </div>
                  {#if job.error}
                    <div class="sub bad">{tError(job.error)}</div>
                  {:else if job.summary}
                    <div class="sub">{t(job.summary.key, job.summary.args)}</div>
                  {/if}
                  {#if job.failures > 0}
                    <div class="sub warn">{t('queue-failures', { count: job.failures })}</div>
                  {/if}
                </div>
                <div class="acts">
                  <Button kind="ghost" onclick={() => go(jobScreen(job.kind))}>{t('queue-open')}</Button>
                  <button class="x" title={t('queue-dismiss')} aria-label={t('queue-dismiss')} onclick={() => dismissJob(job.id)}>
                    <Icon name="x" />
                  </button>
                </div>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/if}
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px;
    max-width: 880px;
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    margin-bottom: 18px;
  }
  h1 {
    margin: 0 0 4px;
    font-size: 18px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 22px 0 10px;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.4px;
    text-transform: uppercase;
  }
  .count {
    padding: 1px 7px;
    border-radius: 9px;
    background: var(--surface-3);
    color: var(--text);
    font-size: 11px;
  }
  .muted {
    margin: 0;
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .none {
    padding: 4px 2px 8px;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    margin-top: 72px;
    text-align: center;
    color: var(--text-dim);
  }
  .empty strong {
    color: var(--text);
    font-size: 15px;
  }
  .job {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .job.queued {
    border-style: dashed;
  }
  .job.running {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  }
  .ico {
    display: grid;
    place-items: center;
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: var(--radius-md);
    background: var(--surface-3);
    color: var(--text-muted);
  }
  .running .ico {
    color: var(--accent);
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13.5px;
  }
  .line .num {
    margin-left: auto;
  }
  .sub {
    margin-top: 3px;
    font-size: 12.5px;
    color: var(--text-muted);
  }
  .sub.warn {
    color: var(--warning);
  }
  .sub.bad {
    color: var(--danger);
  }
  .file {
    margin-left: 6px;
    color: var(--text-dim);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 8px;
  }
  .bar progress {
    flex: 1;
    height: 8px;
    accent-color: var(--accent);
  }
  .bar .num {
    min-width: 150px;
    text-align: right;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 8px;
    border-radius: 9px;
    font-size: 11.5px;
    font-weight: 600;
  }
  .badge.done {
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success);
  }
  .badge.canceled {
    background: var(--surface-3);
    color: var(--text-muted);
  }
  .badge.failed {
    background: color-mix(in srgb, var(--danger) 18%, transparent);
    color: var(--danger);
  }
  .acts {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .x {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    background: none;
    border: 0;
    border-radius: var(--radius-md);
    color: var(--text-dim);
    cursor: pointer;
  }
  .x:hover {
    background: var(--surface-3);
    color: var(--text);
  }
</style>
