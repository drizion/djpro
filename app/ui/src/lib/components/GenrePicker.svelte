<!-- Escolher um gênero buscando na lista (ou criando um novo): a lista abre ao focar, filtra ao
     digitar e o item destacado é o que o Enter escolhe, então nunca fica a dúvida do que foi aceito. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../i18n';
  import type { GenreCount } from '../ipc';

  let {
    genres,
    onpick,
    oncancel,
    allowCreate = true,
  }: {
    genres: GenreCount[];
    /** Oferece "criar" quando o texto não é de nenhum gênero (desligado ao escolher só entre os estilos de uma família). */
    allowCreate?: boolean;
    /** Chamado com o nome escolhido (de um gênero existente ou o digitado, para criar). */
    onpick: (name: string) => void;
    oncancel: () => void;
  } = $props();

  let query = $state('');
  let active = $state(0);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLUListElement>();

  /** Sem acento e sem caixa, para "forro" achar "Forró". */
  const norm = (s: string): string => s.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase().trim();

  type Option = { kind: 'genre'; genre: GenreCount } | { kind: 'create'; name: string };

  const options = $derived.by((): Option[] => {
    const q = norm(query);
    const found = genres
      .map((g) => {
        const names = [g.name, ...g.aliases].map(norm);
        const rank = !q ? 2 : names.some((n) => n.startsWith(q)) ? 0 : names.some((n) => n.includes(q)) ? 1 : -1;
        return { g, rank };
      })
      .filter((x) => x.rank >= 0)
      .sort((a, b) => a.rank - b.rank || a.g.name.localeCompare(b.g.name))
      .map((x): Option => ({ kind: 'genre', genre: x.g }));
    const name = query.trim();
    // Criar só se o texto não é exatamente um gênero que já existe.
    const exists = genres.some((g) => norm(g.name) === norm(name));
    return allowCreate && name && !exists ? [...found, { kind: 'create', name }] : found;
  });

  // Ao digitar, o destaque volta para o melhor resultado.
  $effect(() => {
    void query;
    active = 0;
  });

  // O item destacado fica à vista quando se navega com as setas.
  $effect(() => {
    void active;
    list?.children[active]?.scrollIntoView({ block: 'nearest' });
  });

  /** Sem espaço embaixo (campo perto do rodapé), a lista abre para cima. */
  let up = $state(false);

  onMount(() => {
    input?.focus();
    const r = input?.getBoundingClientRect();
    if (r) up = window.innerHeight - r.bottom < 290 && r.top > window.innerHeight - r.bottom;
  });

  function pick(o: Option | undefined): void {
    if (!o) return;
    onpick(o.kind === 'genre' ? o.genre.name : o.name);
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = options.length;
      if (n) active = (active + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      pick(options[active]);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      oncancel();
    }
  }
</script>

<div class="picker">
  <input
    bind:this={input}
    bind:value={query}
    role="combobox"
    aria-expanded="true"
    aria-controls="genre-picker-list"
    aria-activedescendant="genre-picker-{active}"
    aria-autocomplete="list"
    autocomplete="off"
    placeholder={t('gar-genre-placeholder')}
    {onkeydown}
    onblur={oncancel}
  />
  <!-- `mousedown` escolhe antes de o campo perder o foco (que fecharia a lista). -->
  <ul id="genre-picker-list" role="listbox" class:up bind:this={list}>
    {#each options as o, i (o.kind === 'genre' ? o.genre.id : 'new')}
      <li
        id="genre-picker-{i}"
        role="option"
        aria-selected={i === active}
        class:on={i === active}
        class:create={o.kind === 'create'}
        onmousedown={(e) => {
          e.preventDefault();
          pick(o);
        }}
        onmousemove={() => (active = i)}
      >
        {#if o.kind === 'genre'}
          <i style:background={o.genre.color}></i>
          <span class="name">{o.genre.name}</span>
          {#if o.genre.favorite}<span class="star" aria-hidden="true">★</span>{/if}
          <span class="num cnt">{o.genre.tracks}</span>
        {:else}
          <span class="plus" aria-hidden="true">+</span>
          <span class="name">{t('genre-picker-create', { name: o.name })}</span>
          <kbd>Enter</kbd>
        {/if}
      </li>
    {:else}
      <li class="empty" role="presentation">{t('genre-picker-empty')}</li>
    {/each}
  </ul>
</div>

<style>
  .picker {
    position: relative;
    display: inline-block;
  }
  input {
    width: 220px;
    height: 30px;
    padding: 0 12px;
    background: var(--bg);
    border: 1px solid var(--accent);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    outline: none;
  }
  ul {
    position: absolute;
    z-index: 20;
    top: calc(100% + 6px);
    left: 0;
    width: 280px;
    max-height: 260px;
    overflow-y: auto;
    margin: 0;
    padding: 4px;
    list-style: none;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    box-shadow: 0 8px 24px color-mix(in srgb, black 40%, transparent);
  }
  ul.up {
    top: auto;
    bottom: calc(100% + 6px);
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: 6px;
    font-size: 12.5px;
    cursor: pointer;
  }
  li.on {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
  li.empty {
    color: var(--text-dim);
    cursor: default;
  }
  i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .star {
    color: var(--accent);
    font-size: 11px;
  }
  .cnt {
    flex: none;
    color: var(--text-dim);
    font-size: 11px;
  }
  .create {
    border-top: 1px solid var(--border);
    margin-top: 2px;
    color: var(--accent);
  }
  .plus {
    flex: none;
    width: 8px;
    text-align: center;
    font-weight: 700;
  }
  kbd {
    padding: 0 5px;
    background: var(--surface-3);
    border-radius: 4px;
    color: var(--text-muted);
    font: 10.5px var(--font-mono);
  }
</style>
