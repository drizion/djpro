<!-- Passo 4: resultado e próximos passos (spec §6.5, protótipo 03). -->
<script lang="ts">
  import Button from '../components/ui/Button.svelte';
  import Icon, { type IconName } from '../components/ui/Icon.svelte';
  import Wizard from '../components/Wizard.svelte';
  import { fmt, t } from '../i18n';
  import { go } from '../stores/router.svelte';
  import { scan } from '../stores/scan.svelte';
  import { lib } from '../stores/library.svelte';
  import type { View } from '../ipc';

  const stats = $derived(scan.stats);
  const total = $derived(stats?.total ?? 0);
  const wavCount = $derived(stats?.by_format.find(([f]) => f === 'wav')?.[1] ?? 0);

  // Cor fixa por formato (protótipo 03): WAV azul, MP3 laranja, FLAC verde, AIFF roxo.
  const formatColors: Record<string, string> = {
    wav: 'var(--waveform-low)',
    mp3: 'var(--waveform-mid)',
    flac: 'var(--success)',
    aiff: 'var(--format-aiff)',
  };
  const colorOf = (f: string) => formatColors[f] ?? 'var(--text-muted)';

  type Health = {
    key: string;
    count: number;
    icon: IconName;
    tone: 'warning' | 'danger' | 'muted';
    /** Abre a biblioteca já filtrada (spec §6.5). */
    view?: View;
    search?: string;
  };
  const health = $derived<Health[]>(
    stats
      ? ([
          { key: 'result-missing-artist', count: stats.missing_artist, icon: 'alert', tone: 'warning', search: 'sem:artista' },
          { key: 'result-missing-genre', count: stats.missing_genre, icon: 'alert', tone: 'warning', view: 'no-genre' },
          { key: 'result-missing-bpm', count: stats.missing_bpm, icon: 'waveform', tone: 'muted', view: 'no-bpm' },
          { key: 'result-duplicates', count: stats.possible_duplicates, icon: 'dup', tone: 'danger' },
          { key: 'result-unreadable', count: stats.corrupt, icon: 'x', tone: 'danger', view: 'unreadable' },
        ] satisfies Health[]).filter((h) => h.count > 0)
      : [],
  );

  function openFiltered(h: Health): void {
    lib.query.view = h.view ?? 'all';
    lib.query.genre = null;
    lib.query.folder = null;
    lib.query.search = h.search ?? '';
    go('library');
  }

  let chosen = $state<'convert' | 'analyze' | 'classify' | null>(null);
  const action = $derived(chosen ?? (wavCount > 0 ? 'convert' : 'analyze'));
</script>

<Wizard step={3}>
  <p class="big num">{fmt.number(total)}</p>
  <p class="sub">{t('result-songs-found', { count: total })}</p>

  {#if stats && total > 0}
    <div class="formats">
      <div class="bar">
        {#each stats.by_format as [f, n] (f)}
          <span style:flex={n} style:background={colorOf(f)} title={f}></span>
        {/each}
      </div>
      <div class="legend">
        {#each stats.by_format as [f, n] (f)}
          <span><i style:background={colorOf(f)}></i><b>{f.toUpperCase()}</b> <span class="num">{fmt.number(n)}</span></span>
        {/each}
      </div>
    </div>
  {/if}

  {#if health.length}
    <div class="health">
      {#each health as h (h.key)}
        <button class="chip {h.tone}" onclick={() => openFiltered(h)}>
          <Icon name={h.icon} />
          {t(h.key, { count: fmt.number(h.count) })}
          <Icon name="chevron" size={12} />
        </button>
      {/each}
    </div>
  {/if}

  {#if scan.report?.relocated}<p class="note">{t('scan-relocated', { count: scan.report.relocated })}</p>{/if}
  {#if scan.report?.canceled}<p class="note">{t('scan-canceled')}</p>{/if}
  {#each scan.report?.unreachable_sources ?? [] as p (p)}
    <p class="note warn">{t('scan-unreachable', { path: p })}</p>
  {/each}

  <h2>{t('result-title')}</h2>
  <div class="actions">
    {#if wavCount > 0}
      <button class="card" class:on={action === 'convert'} onclick={() => (chosen = 'convert')}>
        <svg class="illu" viewBox="0 0 224 110" aria-hidden="true">
          <g transform="translate(46 26)"><path class="file" d="M0 4a4 4 0 0 1 4-4h26l12 12v42a4 4 0 0 1-4 4H4a4 4 0 0 1-4-4z" /><rect class="wav" x="5" y="34" width="32" height="14" rx="3" /></g>
          <path class="arrow" d="M100 55h26M120 48l7 7-7 7" />
          <g transform="translate(138 26)"><path class="file" d="M0 4a4 4 0 0 1 4-4h26l12 12v42a4 4 0 0 1-4 4H4a4 4 0 0 1-4-4z" /><rect class="mp3" x="5" y="34" width="32" height="14" rx="3" /></g>
        </svg>
        <strong>{t('result-convert')}</strong>
        <span>{t('result-convert-hint', { count: fmt.number(wavCount) })}</span>
      </button>
    {/if}
    <button class="card" class:on={action === 'analyze'} onclick={() => (chosen = 'analyze')}>
      <svg class="illu" viewBox="0 0 224 110" aria-hidden="true">
        {#each Array.from({ length: 45 }, (_, i) => i) as i (i)}
          {@const h = 8 + 22 * Math.abs(Math.sin(i * 0.9) * Math.cos(i * 0.31))}
          <rect class="lo" x={22 + i * 4} y={48 - h} width="2" height={h * 2} />
          <rect class="mi" x={22 + i * 4} y={48 - h * 0.5} width="2" height={h} />
        {/each}
        <rect class="tag" x="76" y="82" width="72" height="22" rx="4" />
        <text x="112" y="97" text-anchor="middle">128 BPM</text>
      </svg>
      <strong>{t('result-analyze')}</strong>
      <span>{t('result-analyze-hint', { count: stats?.missing_bpm ?? 0 })}</span>
    </button>
    <button class="card" class:on={action === 'classify'} onclick={() => (chosen = 'classify')}>
      <svg class="illu" viewBox="0 0 224 110" aria-hidden="true">
        <rect class="back" x="70" y="20" width="64" height="80" rx="6" transform="rotate(-8 102 60)" />
        <rect class="front" x="90" y="14" width="64" height="80" rx="6" />
        <rect class="cover" x="98" y="22" width="48" height="40" rx="3" />
        <g class="stars"><circle cx="104" cy="74" r="3" /><circle cx="114" cy="74" r="3" /><circle cx="124" cy="74" r="3" /></g>
      </svg>
      <strong>{t('result-classify')}</strong>
      <span>{t('result-classify-hint')}</span>
    </button>
  </div>

  <footer>
    <Button kind="outline" onclick={() => go('library')}>{t('result-go-library')}</Button>
    {#if action === 'convert'}
      <Button kind="primary" icon="convert" onclick={() => go('library')}>
        {t('result-convert-button', { count: wavCount })}
      </Button>
    {/if}
  </footer>
</Wizard>

<style>
  .big {
    margin: 28px 0 0;
    font: 700 64px var(--font-ui);
    letter-spacing: -1px;
  }
  .sub {
    margin: 0 0 28px;
    color: var(--text-muted);
    font-size: 16px;
  }
  .formats {
    width: 800px;
    padding: 18px 20px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 10px;
  }
  .bar span {
    border-radius: 3px;
  }
  .legend {
    display: flex;
    gap: 32px;
    margin-top: 14px;
    font-size: 12px;
  }
  .legend i {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    margin-right: 6px;
  }
  .legend .num {
    color: var(--text-muted);
  }
  .health {
    display: flex;
    gap: 10px;
    width: 800px;
    margin-top: 20px;
    flex-wrap: wrap;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 16px;
    cursor: pointer;
    font-size: 12.5px;
  }
  .chip.warning :global(svg:first-child) {
    color: var(--warning);
  }
  .chip.danger :global(svg:first-child) {
    color: var(--danger);
  }
  .chip.muted :global(svg:first-child) {
    color: var(--text-muted);
  }
  .note {
    color: var(--text-muted);
    margin: 12px 0 0;
  }
  .note.warn {
    color: var(--warning);
  }
  h2 {
    width: 800px;
    margin: 32px 0 14px;
    font-size: 15px;
  }
  .actions {
    display: flex;
    gap: 16px;
    width: 800px;
  }
  .card {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 16px;
    text-align: left;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 10px;
    cursor: pointer;
  }
  .card.on {
    border: 1.5px solid var(--accent);
  }
  .card strong {
    margin-top: 10px;
    font-size: 15px;
  }
  .card span {
    color: var(--text-muted);
    font-size: 12px;
  }
  .illu {
    width: 100%;
    height: 110px;
    border-radius: 8px;
    background: var(--surface-2);
  }
  .file,
  .front {
    fill: var(--surface-3);
    stroke: var(--text-muted);
    stroke-width: 1.5;
  }
  .wav,
  .lo {
    fill: var(--waveform-low);
  }
  .mp3,
  .mi {
    fill: var(--waveform-mid);
  }
  .arrow {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .tag {
    fill: var(--bg);
    stroke: var(--border);
  }
  text {
    fill: var(--accent);
    font: 700 11px var(--font-mono);
  }
  .back {
    fill: var(--surface-3);
    stroke: var(--border);
  }
  .cover {
    fill: var(--accent);
    opacity: 0.6;
  }
  .stars {
    fill: var(--rating);
  }
  footer {
    display: flex;
    gap: 8px;
    margin: 40px 0 48px;
  }
</style>
