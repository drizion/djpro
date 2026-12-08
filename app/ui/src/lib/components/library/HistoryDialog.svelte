<!-- Histórico do arquivo (spec §4.4.3, protótipo 09): linha do tempo antes → depois. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte';
  import { t } from '../../i18n';
  import { ipc, type HistoryEntry, type TrackRow } from '../../ipc';

  let { row, onclose }: { row: TrackRow; onclose: () => void } = $props();

  let entries = $state<HistoryEntry[] | null>(null);

  $effect(() => {
    void ipc.trackHistory(row.id).then((e) => (entries = e));
  });

  const when = (s: number) =>
    new Intl.DateTimeFormat('pt-BR', { dateStyle: 'short', timeStyle: 'short' }).format(s * 1000);

  function origin(o: string): string {
    if (o.startsWith('module:')) return o;
    return t(`history-origin-${o}`);
  }

  function show(field: string, v: string | null): string {
    if (v == null || v === '') return '—';
    if (field === 'file-tags') return t('history-written');
    if (field === 'rating') return '★'.repeat(Number(v)) || '—';
    if (field === 'genre_state') return t(`genre-state-${v}`);
    if (field === 'suggestion_state') {
      try {
        return t(`suggestion-state-${(JSON.parse(v) as { state: string }).state}`);
      } catch {
        return v;
      }
    }
    return v;
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<div class="backdrop" role="presentation" onclick={onclose}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('inspector-history')} onclick={(e) => e.stopPropagation()} onkeydown={() => {}} tabindex="-1">
    <header>
      <Icon name="history" size={18} />
      <h2>{t('inspector-history')}</h2>
      <button class="close" aria-label={t('history-close')} onclick={onclose}><Icon name="x" /></button>
    </header>
    <p class="track">
      <strong>{row.artist ? `${row.artist} — ` : ''}{row.title ?? ''}</strong>
      <code>{row.rel_path}</code>
    </p>

    {#if entries && entries.length === 0}
      <p class="empty">{t('history-empty')}</p>
    {:else if entries}
      <ol>
        {#each entries as e, i (`${e.action}-${e.field}-${i}`)}
          <li class:undone={e.undone}>
            <span class="when num">{when(e.at_unix)}</span>
            <span class="origin">{origin(e.origin)}</span>
            <span class="field">{t(`field-${e.field}`)}</span>
            <span class="change">
              <s>{show(e.field, e.old_value)}</s>
              <span class="arrow">→</span>
              <b>{show(e.field, e.new_value)}</b>
            </span>
            {#if e.undone}<span class="tag">{t('history-undone-tag')}</span>{/if}
          </li>
        {/each}
      </ol>
    {/if}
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
    width: 640px;
    max-height: 78vh;
    overflow-y: auto;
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
    background: none;
    border: 0;
    color: var(--text-muted);
    cursor: pointer;
    display: flex;
  }
  .track {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 14px 0 18px;
  }
  code {
    font: 11px var(--font-mono);
    color: var(--text-dim);
    user-select: text;
  }
  ol {
    margin: 0;
    padding: 0 0 0 16px;
    list-style: none;
    border-left: 2px solid var(--border);
  }
  li {
    position: relative;
    display: grid;
    grid-template-columns: 140px 1fr;
    gap: 2px 12px;
    padding: 8px 0 12px;
  }
  li::before {
    content: '';
    position: absolute;
    left: -23px;
    top: 11px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--surface-1);
    border: 2px solid var(--accent);
  }
  li.undone {
    opacity: 0.5;
  }
  .when {
    color: var(--text-dim);
    font-size: 11px;
  }
  .origin {
    justify-self: start;
    padding: 1px 8px;
    border-radius: 4px;
    background: var(--surface-3);
    color: var(--text-muted);
    font-size: 10.5px;
    font-weight: 600;
  }
  .field {
    font-weight: 600;
  }
  .change {
    display: flex;
    gap: 6px;
    align-items: baseline;
  }
  s {
    color: var(--danger);
    text-decoration: none;
  }
  b {
    color: var(--success);
    font-weight: 500;
  }
  .arrow {
    color: var(--text-dim);
  }
  .tag {
    grid-column: 2;
    justify-self: start;
    font-size: 10.5px;
    color: var(--text-dim);
  }
  .empty {
    color: var(--text-dim);
  }
</style>
