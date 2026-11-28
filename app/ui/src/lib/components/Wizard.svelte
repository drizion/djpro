<!-- Moldura do assistente: barra superior + etapas (protótipo 02/03). -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './ui/Icon.svelte';
  import Logo from './Logo.svelte';
  import { t } from '../i18n';
  import { workspace } from '../stores/workspace.svelte';

  let { step, children }: { step: 0 | 1 | 2 | 3; children: Snippet } = $props();

  const steps = ['wizard-step-workspace', 'wizard-step-folder', 'wizard-step-scan', 'wizard-step-next'];
</script>

<div class="wizard">
  <header class="top">
    <Logo size={24} />
    <strong>{t('app-name')}</strong>
    <span class="file">{workspace.current?.config.workspace.name}.djpro</span>
  </header>

  <ol class="steps">
    {#each steps as key, i (key)}
      <li class:done={i < step} class:current={i === step}>
        <span class="dot">
          {#if i < step}<Icon name="check" size={14} stroke={3} />{:else}{i + 1}{/if}
        </span>
        <span class="label">{t(key)}</span>
      </li>
    {/each}
  </ol>

  <section class="body">
    {@render children()}
  </section>
</div>

<style>
  .wizard {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 48px;
    padding: 0 16px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
  }
  .top strong {
    font-size: 15px;
  }
  .file {
    color: var(--text-muted);
    margin-left: 6px;
  }
  .steps {
    display: flex;
    justify-content: center;
    margin: 24px 0 0;
    padding: 0;
    list-style: none;
  }
  .steps li {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 166px;
    color: var(--text-dim);
    font-size: 12px;
  }
  .steps li + li::before {
    content: '';
    position: absolute;
    top: 11px;
    right: calc(50% + 14px);
    width: calc(100% - 28px);
    height: 2px;
    background: var(--border);
  }
  .steps li.done + li::before,
  .steps li.done + li.current::before {
    background: var(--accent);
  }
  .dot {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: 2px solid var(--border);
    background: var(--surface-2);
    font: 700 11px var(--font-mono);
  }
  .done .dot {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-contrast);
  }
  .current .dot {
    border-color: var(--accent);
    background: var(--bg);
    color: var(--accent);
  }
  .done {
    color: var(--text-muted);
  }
  .current {
    color: var(--text);
    font-weight: 600;
  }
  .body {
    flex: 1;
    overflow: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
</style>
