<script lang="ts">
  import { dismiss, toasts } from '../stores/toast.svelte';
</script>

<div class="toasts" aria-live="polite">
  {#each toasts.list as item (item.id)}
    <div class="toast {item.tone}" role={item.tone === 'error' ? 'alert' : 'status'}>
      <span>{item.text}</span>
      {#if item.action}
        {@const action = item.action}
        <button
          onclick={() => {
            dismiss(item.id);
            void action.run();
          }}>{action.label}</button
        >
      {/if}
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 20px;
    bottom: 40px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 50;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 16px;
    max-width: 420px;
    padding: 10px 14px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.4);
    animation: in 160ms ease-out;
  }
  .toast.error {
    border-color: var(--danger);
  }
  button {
    margin-left: auto;
    background: none;
    border: 0;
    color: var(--accent);
    font-weight: 600;
    cursor: pointer;
  }
  @keyframes in {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
