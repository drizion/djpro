<!-- "Limpar" da lista Para revisar: pede confirmação (modal + caixa de marcar) antes de mandar
     os arquivos das faixas marcadas para a lixeira do SO. Dá para desfazer com Ctrl+Z. -->
<script lang="ts">
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import { t, tError } from '../../i18n';
  import { ipc, isIpcError } from '../../ipc';
  import { clearSelection, refreshSidebar, reload, undo, lib } from '../../stores/library.svelte';
  import { toast } from '../../stores/toast.svelte';

  let { count, onclose }: { count: number; onclose: () => void } = $props();

  let sure = $state(false);
  let busy = $state(false);

  async function clear(): Promise<void> {
    if (!sure || busy) return;
    busy = true;
    try {
      const r = await ipc.reviewClear();
      lib.canUndo = r.can_undo;
      lib.canRedo = r.can_redo;
      clearSelection();
      if (r.trashed) toast(t('review-cleared', { count: r.trashed }), 'info', { label: t('action-undo'), run: undo });
      if (r.failed.length) toast(t('dup-failed', { count: r.failed.length }), 'error');
      onclose();
      await Promise.all([reload(), refreshSidebar()]);
    } catch (e) {
      toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && !busy && onclose()} />

<div class="backdrop" role="presentation" onclick={() => !busy && onclose()}>
  <div
    class="dialog"
    role="alertdialog"
    aria-modal="true"
    aria-label={t('review-clear-title')}
    onclick={(e) => e.stopPropagation()}
    onkeydown={() => {}}
    tabindex="-1"
  >
    <header>
      <Icon name="alert" size={18} />
      <h2>{t('review-clear-title')}</h2>
    </header>
    <p>{t('review-clear-body', { count })}</p>
    <p class="note">{t('review-clear-note')}</p>
    <label class="ack"><input type="checkbox" bind:checked={sure} disabled={busy} /> {t('review-clear-check')}</label>
    <footer>
      <Button kind="ghost" disabled={busy} onclick={onclose}>{t('review-clear-cancel')}</Button>
      <Button kind="primary" icon="trash" disabled={!sure || busy} onclick={clear}>{t('review-clear')}</Button>
    </footer>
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
    display: grid;
    gap: 12px;
    width: 440px;
    max-width: calc(100vw - 48px);
    box-sizing: border-box;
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
    color: var(--warning);
  }
  h2 {
    margin: 0;
    font-size: 15px;
    color: var(--text);
  }
  p {
    margin: 0;
    font-size: 13px;
    color: var(--text);
  }
  .note {
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .ack {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    cursor: pointer;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
