<!-- Conversão (spec §8): WAV → MP3 320 compatível com XDJ, ao lado do original, mantendo o
     original. Prévia de quantas faixas e quanto espaço, andamento e relatório. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { fmt, t, tError } from '../i18n';
  import { ipc, isIpcError, onConvertEvents, type ConvertDone, type ConvertPreview } from '../ipc';
  import { lib, reload, refreshSidebar } from '../stores/library.svelte';
  import { toast } from '../stores/toast.svelte';

  const FORMATS = ['wav', 'aiff', 'flac'] as const;
  /** Padrão da spec §8.1: só WAV; AIFF e FLAC entram com um clique. */
  let chosen = $state<Record<string, boolean>>({ wav: true, aiff: false, flac: false });
  let preview = $state<ConvertPreview | null>(null);
  let progress = $state<{ done: number; total: number } | null>(null);
  let result = $state<ConvertDone | null>(null);

  const formats = $derived(FORMATS.filter((f) => chosen[f]));

  let generation = 0;
  $effect(() => {
    const picked = [...formats];
    const mine = ++generation;
    void ipc
      .convertPreview({ formats: picked, ids: null })
      .then((p) => mine === generation && (preview = p))
      .catch(() => (preview = null));
  });

  async function refresh(): Promise<void> {
    const picked = [...formats];
    preview = await ipc.convertPreview({ formats: picked, ids: null });
  }

  async function start(): Promise<void> {
    result = null;
    progress = { done: 0, total: preview?.tracks ?? 0 };
    try {
      await ipc.convertStart({ formats: [...formats], ids: null });
    } catch (e) {
      progress = null;
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
    }
  }

  onMount(() => {
    let off: (() => void) | undefined;
    void onConvertEvents({
      progress: (p) => (progress = { done: p.done, total: p.total ?? 0 }),
      done: async (d) => {
        progress = null;
        result = d;
        lib.canUndo = d.can_undo;
        await Promise.all([refresh(), refreshSidebar(), reload()]);
      },
      failed: (e) => {
        progress = null;
        toast(tError(e.code), 'error');
      },
    }).then((u) => (off = u));
    return () => off?.();
  });

  const saving = $derived(preview ? Math.max(0, preview.bytes - preview.estimated_bytes) : 0);
  const reason = (code: string): string => (code === 'exists' ? t('conv-reason-exists') : tError(code));
</script>

<AppShell active="conversion">
  <div class="page">
    <h1>{t('conv-title')}</h1>

    <section class="hero">
      <div class="side">
        <span class="fmt wav">{formats.join(' · ').toUpperCase() || '—'}</span>
        <strong class="num">{t('conv-tracks', { count: preview?.tracks ?? 0 })}</strong>
        <span class="muted num">{fmt.bytes(preview?.bytes ?? 0)}</span>
      </div>
      <div class="arrow">
        <Icon name="convert" size={28} />
        {#if saving > 0}<span class="muted">{t('conv-saving', { size: fmt.bytes(saving) })}</span>{/if}
      </div>
      <div class="side">
        <span class="fmt mp3">{t('conv-target')}</span>
        <strong class="num">{t('conv-tracks', { count: preview?.tracks ?? 0 })}</strong>
        <span class="muted num">~{fmt.bytes(preview?.estimated_bytes ?? 0)}</span>
      </div>
    </section>

    <section class="opts">
      <div class="row">
        <span class="label">{t('conv-source')}</span>
        <div class="chips">
          {#each FORMATS as f (f)}
            <label class="chip" class:on={chosen[f]}>
              <input type="checkbox" bind:checked={chosen[f]} disabled={progress !== null} />
              {f.toUpperCase()}
            </label>
          {/each}
        </div>
      </div>
      <div class="row">
        <span class="label">{t('conv-preset')}</span>
        <span>{t('conv-preset-xdj')}</span>
      </div>
      <div class="row">
        <span class="label">{t('conv-where')}</span>
        <span>{t('conv-where-beside')} <code>{t('conv-where-beside-example')}</code></span>
      </div>
      <div class="row">
        <span class="label">{t('conv-original')}</span>
        <span>{t('conv-original-keep')}</span>
      </div>
      {#if preview && preview.already > 0}
        <p class="note">{t('conv-already', { count: preview.already })}</p>
      {/if}
    </section>

    <div class="action">
      {#if progress}
        <progress max={progress.total || 1} value={progress.done}></progress>
        <span class="muted num">{t('conv-running', progress)}</span>
        <Button kind="ghost" onclick={() => ipc.convertCancel()}>{t('conv-cancel')}</Button>
      {:else if preview && preview.tracks === 0}
        <span class="muted">{t('conv-none')}</span>
      {:else}
        <Button kind="primary" icon="convert" disabled={!preview?.tracks} onclick={start}>
          {t('conv-start', { count: preview?.tracks ?? 0 })}
        </Button>
      {/if}
    </div>

    {#if result}
      <section class="report">
        <p><Icon name="check" /> <strong>{t('conv-done', { count: result.converted })}</strong>
          <span class="muted num">· {fmt.bytes(result.bytes_in)} → {fmt.bytes(result.bytes_out)}</span></p>
        {#if result.converted > 0}<p class="muted">{t('conv-undo-hint')}</p>{/if}
        {#if result.failed.length}
          <p class="bad"><Icon name="alert" /> {t('conv-failed', { count: result.failed.length })}</p>
          <ul>
            {#each [...new Set(result.failed.map((f) => f.code))] as code (code)}
              <li>{result.failed.filter((f) => f.code === code).length} — {reason(code)}</li>
            {/each}
          </ul>
          {#if preview?.tracks}<Button kind="outline" onclick={start}>{t('conv-retry')}</Button>{/if}
        {/if}
      </section>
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
  h1 {
    margin: 0 0 16px;
    font-size: 18px;
  }
  .hero {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 24px;
    padding: 24px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .side {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  .side strong {
    font-size: 20px;
  }
  .fmt {
    padding: 3px 12px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.5px;
  }
  .fmt.wav {
    background: color-mix(in srgb, var(--waveform-low) 22%, transparent);
    color: var(--waveform-low);
  }
  .fmt.mp3 {
    background: color-mix(in srgb, var(--waveform-mid) 22%, transparent);
    color: var(--waveform-mid);
  }
  .arrow {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    color: var(--accent);
    font-size: 12px;
  }
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .opts {
    margin-top: 16px;
    padding: 4px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .row {
    display: grid;
    grid-template-columns: 110px 1fr;
    align-items: center;
    gap: 12px;
    padding: 12px 0;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
    font-size: 13px;
  }
  .row:last-of-type {
    border-bottom: 0;
  }
  .label {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  code {
    margin-left: 8px;
    color: var(--text-muted);
    font: 11.5px var(--font-mono);
  }
  .chips {
    display: flex;
    gap: 8px;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .chip input {
    accent-color: var(--accent);
  }
  .note {
    margin: 0 0 12px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .action {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-top: 16px;
  }
  .action progress {
    flex: 1;
    height: 8px;
    accent-color: var(--accent);
  }
  .report {
    margin-top: 20px;
    padding: 14px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 13px;
  }
  .report p {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 6px;
  }
  .report .bad {
    color: var(--warning);
  }
  .report ul {
    margin: 0 0 10px;
    padding-left: 28px;
    color: var(--text-muted);
    font-size: 12.5px;
  }
</style>
