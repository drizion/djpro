<!-- Convite para agrupar os gêneros parecidos numa família (spec §11.2.4). -->
<script lang="ts">
  import FamilyDialog from './FamilyDialog.svelte';
  import Icon from './ui/Icon.svelte';
  import { t } from '../i18n';
  import { dismissFamily, familySuggestions } from '../stores/families.svelte';
  import type { FamilySuggestion } from '../genres';

  let { ondone }: { ondone?: () => void } = $props();

  const next = $derived(familySuggestions()[0]);
  let open = $state<FamilySuggestion | null>(null);
</script>

{#if next}
  <div class="banner" role="status">
    <Icon name="sparkle" size={16} />
    <p>{t('fam-banner', { count: next.styles.length + next.duplicates.length, name: next.name })}</p>
    <button class="go" onclick={() => (open = next)}>{t('fam-banner-group', { name: next.name })}</button>
    <button class="later" onclick={() => dismissFamily(next)}>{t('fam-banner-later')}</button>
  </div>
{/if}

{#if open}
  <FamilyDialog suggestion={open} onclose={() => (open = null)} {ondone} />
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: 14px;
    margin: 12px 20px 0;
    padding: 10px 14px;
    background: var(--surface-2);
    border: 1px solid var(--accent);
    border-radius: 10px;
    color: var(--accent);
  }
  p {
    flex: 1;
    margin: 0;
    color: var(--text);
    font-size: 13px;
    line-height: 1.45;
  }
  button {
    flex: none;
    height: 30px;
    padding: 0 14px;
    border-radius: var(--radius-md);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }
  .go {
    background: var(--accent);
    border: 0;
    color: var(--accent-contrast);
  }
  .later {
    background: none;
    border: 0;
    color: var(--text-muted);
    font-weight: 500;
  }
</style>
