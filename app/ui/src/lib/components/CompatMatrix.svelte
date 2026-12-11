<!-- Aparelhos testados com o Pendrive DJPro (spec §14.2.8 item 7, docs/MATRIZ_COMPATIBILIDADE.md). -->
<script lang="ts">
  import { t } from '../i18n';
  import { COMPAT_DEVICES, testedCount } from '../compat';

  const tested = testedCount();
</script>

<details class="compat">
  <summary>{t('compat-title')} · {t('compat-count', { tested, total: COMPAT_DEVICES.length })}</summary>
  <p class="muted">{tested === 0 ? t('compat-none') : t('compat-some')}</p>
  <ul>
    {#each COMPAT_DEVICES as d (d.model)}
      <li class={d.result}>
        <span class="model">{d.model}</span>
        <span class="res">{t(`compat-result-${d.result}`)}</span>
        {#if d.firmware}<span class="fw">{t('compat-firmware', { version: d.firmware })}</span>{/if}
      </li>
    {/each}
  </ul>
  <p class="muted small">{t('compat-note')}</p>
</details>

<style>
  .compat {
    margin: 12px 0;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 8px 12px;
    background: var(--surface-1);
  }
  summary {
    cursor: pointer;
    color: var(--text);
    font-weight: 600;
  }
  ul {
    list-style: none;
    margin: 8px 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 6px;
  }
  li {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }
  .model {
    font-weight: 600;
    color: var(--text);
  }
  .res {
    color: var(--text-muted);
    font-size: 12px;
  }
  li.ok .res {
    color: var(--success);
  }
  li.warn .res {
    color: var(--warning);
  }
  li.fail .res {
    color: var(--danger);
  }
  .fw {
    font-size: 12px;
    color: var(--text-muted);
  }
  .muted {
    color: var(--text-muted);
  }
  .small {
    font-size: 12px;
  }
</style>
