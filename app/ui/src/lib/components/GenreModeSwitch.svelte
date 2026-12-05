<!-- Alterna entre garimpar, treinar o gênero e revisar os gêneros (spec §11.2.3 e §11.2.4). -->
<script lang="ts">
  import { t } from '../i18n';
  import { go, type Screen } from '../stores/router.svelte';
  import { hasFamilies } from '../stores/families.svelte';

  type Mode = 'garimpo' | 'train' | 'refine' | 'review';
  let { active }: { active: Mode } = $props();

  // "Refinar" só faz sentido quando há famílias (gêneros com estilos).
  const modes = $derived<{ id: Mode; key: string }[]>([
    { id: 'garimpo', key: 'mode-garimpar' },
    { id: 'train', key: 'mode-treinar' },
    ...(hasFamilies() || active === 'refine' ? [{ id: 'refine' as const, key: 'mode-refinar' }] : []),
    { id: 'review', key: 'mode-revisar' },
  ]);
</script>

<div class="seg" role="group" aria-label={t('mode-switch')}>
  {#each modes as m (m.id)}
    <button class:on={m.id === active} aria-pressed={m.id === active} onclick={() => m.id !== active && go(m.id as Screen)}>
      {t(m.key)}
    </button>
  {/each}
</div>

<style>
  .seg {
    flex: none;
    display: inline-flex;
    padding: 2px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  button {
    height: 24px;
    padding: 0 12px;
    background: none;
    border: 0;
    border-radius: 6px;
    color: var(--text-muted);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
  }
  button:hover:not(.on) {
    color: var(--text);
  }
  button.on {
    background: var(--surface-3);
    color: var(--text);
    font-weight: 600;
    cursor: default;
  }
</style>
