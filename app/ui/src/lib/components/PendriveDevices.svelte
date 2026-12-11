<!-- Perfil por aparelho na prévia do pendrive (spec §14.2.8): o DJ escolhe os aparelhos que quer
     atender e a prévia lista o que não toca neles. Só informa; nunca bloqueia nem muda o que é gravado. -->
<script lang="ts">
  import { t } from '../i18n';
  import type { CompatReport } from '../ipc';
  import { loadDevices, saveDevices, toggleDevice } from '../pendriveDevices';

  let { compat, filesystem }: { compat: CompatReport[]; filesystem: string } = $props();

  let chosen = $state<string[]>(loadDevices());
  const fsLabel: Record<string, string> = { fat32: 'FAT32', exfat: 'exFAT' };
  let open = $state<string | null>(null);

  const order = $derived(compat.map((c) => c.id));
  const shown = $derived(compat.filter((c) => chosen.includes(c.id)));

  function toggle(id: string): void {
    chosen = toggleDevice(chosen, id, order);
    saveDevices(chosen);
  }
</script>

<section class="devices" aria-label={t('pda-compat-title')}>
  <b>{t('pda-compat-title')}</b>
  <span class="dim">{t('pda-compat-hint')}</span>
  <div class="chips">
    {#each compat as c (c.id)}
      <label class="chip" class:on={chosen.includes(c.id)}>
        <input type="checkbox" checked={chosen.includes(c.id)} onchange={() => toggle(c.id)} />
        {c.name}
      </label>
    {/each}
  </div>
  {#each shown as c (c.id)}
    <div class="result">
      <div class="line">
        <span class:bad={c.unplayable > 0} class:good={c.unplayable === 0}>
          {c.unplayable === 0 ? '✓' : '!'}
          {c.unplayable === 0 ? t('pda-compat-all-ok', { name: c.name }) : t('pda-compat-some', { count: c.unplayable, name: c.name })}
        </span>
        {#if c.source !== 'testado'}<span class="badge">{t(`pda-compat-source-${c.source}`)}</span>{/if}
        {#if c.unplayable > 0}
          <button type="button" class="link" onclick={() => (open = open === c.id ? null : c.id)}>
            {open === c.id ? t('pda-compat-hide') : t('pda-compat-show')}
          </button>
        {/if}
      </div>
      {#if !c.filesystem_ok}
        <div class="fs">! {t('pda-compat-fs', { name: c.name, fs: fsLabel[filesystem] ?? filesystem })}</div>
      {/if}
      {#if open === c.id}
        <ul class="tracks">
          {#each c.sample as s (s.path)}
            <li><code>{s.path}</code><span class="dim">{s.why.map((w) => t(`pda-compat-why-${w}`)).join(' · ')}</span></li>
          {/each}
          {#if c.unplayable > c.sample.length}
            <li class="dim">{t('pda-more', { count: c.unplayable - c.sample.length })}</li>
          {/if}
        </ul>
      {/if}
    </div>
  {/each}
  <p class="note">{t('pda-compat-note')}</p>
</section>

<style>
  .devices {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .dim,
  .note {
    color: var(--text-dim);
  }
  .note {
    margin: 0;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    cursor: pointer;
    color: var(--text-muted);
  }
  .chip.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .chip input {
    accent-color: var(--accent);
  }
  .result {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .good {
    color: var(--success);
  }
  .bad,
  .fs {
    color: var(--warning);
  }
  .badge {
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-dim);
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    cursor: pointer;
    text-decoration: underline;
  }
  .tracks {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .tracks li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  code {
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
  }
</style>
