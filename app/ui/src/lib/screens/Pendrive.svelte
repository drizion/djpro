<!-- Pendrive DJPro (spec §14.2.8, experimental): escolher e preparar o pendrive. Só leitura até
     o DJ clicar em "Preparar"; pendrives recusados aparecem com o motivo, sem botão de forçar. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import PendriveApply from '../components/PendriveApply.svelte';
  import CompatMatrix from '../components/CompatMatrix.svelte';
  import { fmt, t, tError } from '../i18n';
  import { ipc, isIpcError, type Drive } from '../ipc';
  import { whenParts } from '../pendriveWhen';
  import { go } from '../stores/router.svelte';
  import { isExperimentalOn, loadExperimental, experimental } from '../stores/pendrive.svelte';
  import { toast } from '../stores/toast.svelte';

  let drives = $state<Drive[]>([]);
  let selected = $state<string | null>(null);
  let hasKey = $state(false);
  let busy = $state(false);
  let showReasons = $state(false);
  let applying = $state<'plan' | 'backups' | null>(null);

  const on = $derived(isExperimentalOn('pendrive'));
  const current = $derived(drives.find((d) => d.mount === selected) ?? null);

  const fail = (e: unknown): void => toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');

  async function scan(): Promise<void> {
    try {
      drives = await ipc.pendriveList();
      hasKey = (await ipc.pendriveKeyStatus()).fingerprint !== null;
      if (!drives.some((d) => d.mount === selected)) {
        selected = (drives.find((d) => d.status === 'new') ?? drives[0])?.mount ?? null;
      }
    } catch (e) {
      fail(e);
    }
  }

  onMount(() => {
    void loadExperimental().then(() => (isExperimentalOn('pendrive') ? scan() : undefined));
  });

  async function prepare(): Promise<void> {
    if (!current) return;
    busy = true;
    try {
      await ipc.pendrivePrepare(current.mount);
      toast(t('pd-prepared'));
      await scan();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  const label = (d: Drive): string => d.mount.replace(/[\\/]+$/, '');
  const reasonText = (d: Drive): string => (d.reason ? tError(d.reason) : '');

  function whenText(value: string): string | null {
    const w = whenParts(value);
    if (!w) return null;
    if (w.kind === 'date') {
      return w.time ? t('pd-when-date-time', { date: w.date, time: w.time }) : t('pd-when-date', { date: w.date });
    }
    return t(w.kind === 'today' ? 'pd-when-today' : 'pd-when-yesterday', { time: w.time });
  }

  /** "1.020 faixas · última aplicação ontem 22:10"; sem aplicação ainda, "preparado em …". */
  function djproInfo(d: Drive): string {
    const parts: string[] = [];
    if (d.tracks !== null) parts.push(t('pd-drive-tracks', { count: d.tracks }));
    const when = d.last_applied ? whenText(d.last_applied) : null;
    if (when) parts.push(t('pd-drive-last', { when }));
    else if (d.created) parts.push(t('pd-prepared-on', { date: d.created }));
    return parts.length ? ` · ${parts.join(' · ')}` : '';
  }

  const reasons = [
    { key: 'traces', fixAction: false },
    { key: 'marker', fixAction: false },
    { key: 'fs', fixAction: false },
    { key: 'key', fixAction: true },
    { key: 'tampered', fixAction: false },
    { key: 'big', fixAction: false },
  ];
</script>

<AppShell active="integrations">
  <div class="page">
    {#if !applying}
      <div class="title">
        <h1>{t('pd-title')}</h1>
        <span class="badge">{t('exp-badge')}</span>
      </div>
    {/if}

    {#if experimental.loaded && !on}
      <p class="muted">{t('pd-off')}</p>
      <Button kind="outline" onclick={() => go('settings')}>{t('pd-open-settings')}</Button>
    {:else if applying && current}
      <PendriveApply
        mount={current.mount}
        name={`${current.label || label(current)} (${label(current)})`}
        startAt={applying}
        onclose={() => {
          applying = null;
          void scan();
        }}
      />
    {:else if showReasons}
      <p class="muted lead">{t('pd-reasons-intro')}</p>
      <div class="reasons">
        {#each reasons as r (r.key)}
          <section class="reason">
            <h3><i>✕</i>{t(`pd-reason-${r.key}-title`)}</h3>
            <p>{t(`pd-reason-${r.key}`)}</p>
            <p class="fix"><b>{t('pd-reason-what')}</b> {t(`pd-reason-${r.key}-fix`)}</p>
            {#if r.fixAction}<Button kind="outline" onclick={() => go('settings')}>{t('pd-open-settings')}</Button>{/if}
          </section>
        {/each}
      </div>
      <p class="footer muted">{t('pd-reasons-footer')}</p>
      <Button kind="outline" onclick={() => (showReasons = false)}>{t('pd-reasons-close')}</Button>
    {:else}
      <p class="muted lead">{t('pd-intro')}</p>
      <CompatMatrix />
      <div class="cols">
        <div class="list">
          <div class="listhead">
            <span class="lbl">{t('pd-connected')}</span>
            <button class="link" onclick={scan}>↻ {t('pd-rescan')}</button>
          </div>
          {#each drives as d (d.mount)}
            <button
              class="drive"
              class:on={d.mount === selected}
              class:refused={d.status === 'refused'}
              onclick={() => (selected = d.mount)}
            >
              <span class="usb"><Icon name="export" size={20} /></span>
              <span class="info">
                <b>{d.label || label(d)} <span class="mono">{label(d)}</span></b>
                <span class="muted">
                  {fmt.bytes(d.total)} · {d.filesystem}
                  {#if d.status === 'djpro'}{djproInfo(d)}{/if}
                  {#if d.status === 'refused'} · {reasonText(d)}{/if}
                  {#if d.status !== 'refused' && d.partition === 'gpt'} · <span class="gpt">! {t('pd-partition-gpt-short')}</span>{/if}
                </span>
              </span>
              <span class="status {d.status}">
                {d.status === 'djpro' ? `✓ ${t('pd-status-djpro')}` : d.status === 'new' ? t('pd-status-new') : t('pd-status-refused')}
              </span>
            </button>
          {:else}
            <p class="muted">{t('pd-none')}</p>
          {/each}
          <p class="muted small">
            {t('pd-refused-hint')}
            <button class="link" onclick={() => (showReasons = true)}>{t('pd-reasons-open')}</button>
          </p>
        </div>

        <aside class="side">
          {#if current?.status === 'new'}
            <div class="lbl accent">{t('pd-prepare-label')}</div>
            <h2>{current.label || label(current)} <span class="mono">{label(current)}</span></h2>
            <p class="muted">{t('pd-free', { size: fmt.bytes(current.free) })}</p>
            <ul class="checks">
              <li><b>✓ {t('pd-check-clean')}</b><span>{t('pd-check-clean-hint')}</span></li>
              <li><b>✓ {t('pd-check-fs')}</b><span>{t('pd-check-fs-hint', { fs: current.filesystem })}</span></li>
              <li><b>{hasKey ? '✓' : '•'} {t('pd-check-key')}</b><span>{t('pd-check-key-hint')}</span></li>
              {#if current.partition === 'gpt'}
                <li class="warn"><b>! {t('pd-check-partition-gpt')}</b><span>{t('pd-check-partition-gpt-hint')}</span></li>
              {:else if current.partition === 'mbr'}
                <li><b>✓ {t('pd-check-partition-mbr')}</b><span>{t('pd-check-partition-mbr-hint')}</span></li>
              {/if}
            </ul>
            <div class="create">
              <div class="lbl">{t('pd-will-create')}</div>
              <code>{label(current)}/PIONEER/  {label(current)}/Contents/  {label(current)}/.djpro/pendrive.json</code>
              <p class="muted">{t('pd-will-create-hint')}</p>
            </div>
            <div class="actions">
              <Button kind="primary" disabled={busy} onclick={prepare}>{t('pd-prepare-button')}</Button>
            </div>
          {:else if current?.status === 'djpro'}
            <div class="lbl accent">{t('pd-djpro-panel')}</div>
            <h2>{current.label || label(current)} <span class="mono">{label(current)}</span></h2>
            <p class="muted">{t('pd-free', { size: fmt.bytes(current.free) })}</p>
            <p>{t('pd-djpro-hint')}</p>
            {#if current.partition === 'gpt'}
              <p class="gpt-note"><b>! {t('pd-check-partition-gpt')}</b> {t('pd-check-partition-gpt-hint')}</p>
            {/if}
            <div class="actions">
              <Button kind="outline" onclick={() => (applying = 'backups')}>{t('pda-backups-open')}</Button>
              <Button kind="primary" onclick={() => (applying = 'plan')}>{t('pda-apply')}</Button>
            </div>
          {:else if current}
            <div class="lbl danger">{t('pd-status-refused')}</div>
            <h2>{current.label || label(current)} <span class="mono">{label(current)}</span></h2>
            <p>{reasonText(current)}</p>
            <Button kind="outline" onclick={() => (showReasons = true)}>{t('pd-reasons-open')}</Button>
          {:else}
            <p class="muted">{t('pd-pick')}</p>
          {/if}
        </aside>
      </div>
    {/if}
  </div>
</AppShell>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
    padding: 20px 28px 40px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h1 {
    margin: 0;
    font-size: 20px;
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
  .muted {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .lead {
    max-width: 680px;
    margin: 8px 0 18px;
    line-height: 1.5;
  }
  .small {
    margin-top: 12px;
    line-height: 1.5;
  }
  .mono {
    font: 12px var(--font-mono);
    color: var(--text-dim);
    font-weight: 400;
  }
  .cols {
    display: flex;
    gap: 28px;
    align-items: flex-start;
  }
  .list {
    width: 560px;
    flex: none;
  }
  .listhead {
    display: flex;
    align-items: center;
    margin-bottom: 10px;
  }
  .lbl {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .lbl.accent {
    color: var(--accent);
  }
  .lbl.danger {
    color: var(--danger);
  }
  .link {
    margin-left: auto;
    padding: 0;
    background: none;
    border: 0;
    color: var(--accent);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .small .link {
    margin-left: 4px;
  }
  .drive {
    display: grid;
    grid-template-columns: 44px 1fr auto;
    gap: 14px;
    align-items: center;
    width: 100%;
    margin-bottom: 10px;
    padding: 12px 14px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .drive.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 6%, var(--surface-1));
  }
  .drive.refused {
    opacity: 0.85;
  }
  .usb {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 10px;
    background: var(--surface-2);
    color: var(--text-muted);
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .info b {
    font-size: 14px;
  }
  .status {
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
  }
  .status.djpro {
    background: color-mix(in srgb, var(--success) 14%, transparent);
    color: var(--success);
  }
  .status.new {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
  }
  .status.refused {
    background: color-mix(in srgb, var(--danger) 14%, transparent);
    color: var(--danger);
  }
  .side {
    flex: 1;
    min-width: 0;
    padding: 22px 24px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 14px;
  }
  .side h2 {
    margin: 6px 0 2px;
    font-size: 18px;
  }
  .checks {
    margin: 12px 0;
    padding: 0;
    list-style: none;
  }
  .checks li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 9px 0;
    border-bottom: 1px solid var(--border);
    font-size: 12.5px;
  }
  .checks li:last-child {
    border-bottom: 0;
  }
  .checks span {
    color: var(--text-dim);
  }
  .checks li.warn b,
  .gpt,
  .gpt-note b {
    color: var(--warning);
  }
  .gpt-note {
    font-size: 12.5px;
    color: var(--text-dim);
  }
  .create {
    margin-top: 14px;
    padding: 12px 14px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .create code {
    display: block;
    margin: 6px 0;
    font: 11.5px var(--font-mono);
    color: var(--text-muted);
    word-break: break-all;
  }
  .actions {
    display: flex;
    gap: 10px;
    justify-content: flex-end;
    margin-top: 18px;
  }
  .reasons {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 16px;
    max-width: 1100px;
  }
  .reason {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px 18px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    font-size: 12.5px;
  }
  .reason h3 {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    font-size: 14px;
  }
  .reason h3 i {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger);
    font-style: normal;
    font-size: 11px;
  }
  .reason p {
    margin: 0;
    color: var(--text-muted);
    line-height: 1.55;
  }
  .fix {
    margin-top: auto;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .fix b {
    color: var(--text);
  }
  .footer {
    max-width: 1100px;
    margin: 18px 0 12px;
    line-height: 1.55;
  }
</style>
