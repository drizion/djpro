<!-- Garimpo (spec §12): triagem rápida de faixas, uma por vez, quase toda pelo teclado. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from '../components/AppShell.svelte';
  import GenreModeSwitch from '../components/GenreModeSwitch.svelte';
  import GenrePicker from '../components/GenrePicker.svelte';
  import Stars from '../components/Stars.svelte';
  import Button from '../components/ui/Button.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import WaveformPanel from '../components/library/WaveformPanel.svelte';
  import { fmt, t } from '../i18n';
  import { isFirstBeatKeepGridKey, isFirstBeatKey } from '../shortcuts';
  import { ipc, type ArtistCount, type GenreCount } from '../ipc';
  import { familyOf, findGenre, isUnused, stylesOf } from '../genres';
  import { labelOf, shown } from '../stores/families.svelte';
  import { go } from '../stores/router.svelte';
  import {
    bpmPref,
    bpmRanges,
    genreChoices,
    genreSuggestionFor,
    lib,
    refreshSidebar,
    rejectSuggestions,
    suggestionFor,
    suggestionText,
    type BpmRange,
  } from '../stores/library.svelte';
  import {
    FILTERS,
    acceptAlternative,
    acceptGenreSuggestion,
    clearRefine,
    confirmGenre,
    doubtGenre,
    acceptSuggestion,
    current,
    detectBpm,
    redetectBpm,
    refine,
    refineCount,
    gar,
    jumpBars,
    jumpToPreview,
    jumpToStart,
    leave,
    next,
    nextRow,
    prev,
    setAutoSuggest,
    setLearn,
    setAutoplay,
    setPrepRange,
    setShowMarked,
    setShuffle,
    setBpm,
    setFilter,
    setRefineFolder,
    setGenre,
    setRating,
    start,
    summarize,
    toggleRefine,
    toggleRemove,
    undoLast,
    type Filter,
  } from '../stores/garimpo.svelte';
  import { addMemoryCue, setFirstBeat, togglePlay } from '../stores/waveform.svelte';

  /** Busca de gênero aberta (tecla G ou o botão). */
  let picking = $state(false);
  let bpmRange = $state<BpmRange>('default');
  // As sugestões automáticas de BPM seguem a faixa de andamento escolhida aqui.
  $effect(() => setPrepRange(bpmRange));
  /** Menu flutuante aberto: opções da sessão, faixa de BPM ou lista de atalhos. */
  let menu = $state<'options' | 'range' | 'keys' | 'filters' | null>(null);
  /** Painel lateral com os números da sessão (lembra a escolha). */
  let panel = $state(localStorage.getItem('djpro.garimpo.panel') === '1');

  function togglePanel(): void {
    panel = !panel;
    localStorage.setItem('djpro.garimpo.panel', panel ? '1' : '0');
  }

  const toggleMenu = (m: 'options' | 'range' | 'keys' | 'filters'): void => {
    menu = menu === m ? null : m;
  };

  // ---- Filtros avançados: gêneros, faixas de BPM, pasta e artistas ----
  const BPM_PRESETS: [number, number][] = [
    [60, 100],
    [100, 115],
    [115, 124],
    [124, 130],
    [130, 140],
    [140, 180],
  ];
  let customMin = $state('');
  let customMax = $state('');
  let artistText = $state('');
  let artistResults = $state<ArtistCount[]>([]);
  let artistTimer: ReturnType<typeof setTimeout> | undefined;

  const sameRange = (a: [number, number], b: [number, number]): boolean => a[0] === b[0] && a[1] === b[1];
  const bpmLabel = ([a, b]: [number, number]): string => `${a}–${b} BPM`;
  const baseName = (p: string): string => p.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || p;

  // Gêneros do filtro: só os favoritos (e os já escolhidos) até pedir "Ler mais"; a busca olha todos.
  let genreText = $state('');
  let genresOpen = $state(localStorage.getItem('djpro.garimpo.genresOpen') === '1');
  const shownGenres = $derived.by(() => {
    const q = genreText.trim().toLowerCase();
    if (q) return lib.genres.filter((g) => g.name.toLowerCase().includes(q));
    // Sem música e sem estrela: oculto (a busca acima ainda acha).
    const used = lib.genres.filter((g) => !isUnused(lib.genres, g) || refine.genres.includes(g.id));
    if (genresOpen) return used;
    return used.filter((g) => g.favorite || refine.genres.includes(g.id));
  });
  const hiddenGenres = $derived(lib.genres.filter((g) => !isUnused(lib.genres, g) || refine.genres.includes(g.id)).length - shownGenres.length);

  function toggleGenresOpen(): void {
    genresOpen = !genresOpen;
    localStorage.setItem('djpro.garimpo.genresOpen', genresOpen ? '1' : '0');
  }

  function searchArtists(): void {
    clearTimeout(artistTimer);
    artistTimer = setTimeout(() => {
      void ipc.artistsList(artistText, 30).then((r) => (artistResults = r)).catch(() => {});
    }, 150);
  }

  function openFilters(): void {
    toggleMenu('filters');
    if (menu === 'filters' && !artistResults.length) searchArtists();
  }

  function addCustomRange(): void {
    const a = Number(customMin.replace(',', '.'));
    const b = Number(customMax.replace(',', '.'));
    if (!(a > 0 && b > 0)) return;
    const range: [number, number] = [Math.min(a, b), Math.max(a, b)];
    if (!refine.bpm.some((r) => sameRange(r, range))) toggleRefine('bpm', range);
    customMin = customMax = '';
  }

  /** Pastas da biblioteca em lista plana, com o recuo da profundidade. */
  const folderOptions = $derived(
    lib.folders.flatMap((src) => [
      { value: `${src.id}:`, label: baseName(src.root_path), depth: 0 },
      ...src.folders.map((f) => ({ value: `${src.id}:${f.path}`, label: baseName(f.path), depth: f.path.split('/').length })),
    ]),
  );
  const folderValue = $derived(refine.folder ? `${refine.folder.source}:${refine.folder.path}` : '');
  const folderName = $derived(folderOptions.find((o) => o.value === folderValue)?.label ?? '');
  const genreName = (id: number): string => lib.genres.find((g) => g.id === id)?.name ?? String(id);

  function pickFolder(value: string): void {
    if (!value) return setRefineFolder(null);
    const i = value.indexOf(':');
    setRefineFolder({ source: Number(value.slice(0, i)), path: value.slice(i + 1) });
  }

  /** Clique fora do menu aberto fecha. */
  function onwindowclick(e: MouseEvent): void {
    if (menu && !(e.target as HTMLElement | null)?.closest('[data-pop]')) menu = null;
  }

  onMount(() => {
    void refreshSidebar();
    void start();
    return () => {
      leave();
    };
  });

  const row = $derived(current());
  /**
   * Primeiro toque: gêneros soltos e famílias. Um estilo favorito traz a família dele para cá,
   * então "Funk" ocupa um botão só e não dez (spec §11.2.4).
   */
  const favorites = $derived.by(() => {
    const out: GenreCount[] = [];
    for (const g of lib.genres) {
      const top = g.parent === null ? g : familyOf(lib.genres, g);
      if (!top || out.includes(top)) continue;
      if (g.favorite || (g.parent === null && stylesOf(lib.genres, g.id).some((s) => s.favorite))) out.push(top);
    }
    // Quem tem mais músicas vem primeiro; a família conta os estilos dela (empate: ordem alfabética).
    const total = (g: GenreCount): number => g.tracks + stylesOf(lib.genres, g.id).reduce((n, s) => n + s.tracks, 0);
    return out.sort((a, b) => total(b) - total(a) || a.name.localeCompare(b.name));
  });
  /** Favoritos com tecla de atalho (1–8); o resto fica atrás de "Ler mais". */
  const FAV_VISIBLE = 8;
  let favOpen = $state(localStorage.getItem('djpro.garimpo.favOpen') === '1');
  const shownFavorites = $derived(favOpen ? favorites : favorites.slice(0, FAV_VISIBLE));
  const hiddenFavorites = $derived(Math.max(0, favorites.length - FAV_VISIBLE));
  function toggleFavOpen(): void {
    favOpen = !favOpen;
    localStorage.setItem('djpro.garimpo.favOpen', favOpen ? '1' : '0');
  }
  /** Família aberta no segundo toque (null = primeiro toque). */
  let openFamily = $state<GenreCount | null>(null);
  const familyStyles = $derived(openFamily ? stylesOf(lib.genres, openFamily.id) : []);
  const styleCount = (g: GenreCount): number => stylesOf(lib.genres, g.id).length;
  /** O gênero da faixa é este botão (ou um estilo dele). */
  const chipOn = (g: GenreCount): boolean => {
    const cur = findGenre(lib.genres, row?.genre);
    return !!cur && (cur.id === g.id || cur.parent === g.id);
  };
  // Ao trocar de faixa, volta ao primeiro toque.
  $effect(() => {
    void row?.id;
    openFamily = null;
  });

  /** Primeiro toque: gênero solto salva na hora; família abre os estilos. */
  function pickTop(g: GenreCount): void {
    if (styleCount(g) > 0) openFamily = g;
    else void setGenre(g.name);
  }

  function pickStyle(g: GenreCount): void {
    openFamily = null;
    void setGenre(g.name);
  }

  /** "Só a família": confirma a faixa na família e ela entra na fila Refinar. */
  function pickOnlyFamily(): void {
    const f = openFamily;
    openFamily = null;
    if (f) void setGenre(f.name);
  }
  const suggestion = $derived(row ? suggestionFor(row.id) : undefined);
  /** Confiança abaixo do mínimo dos Ajustes: mostra outros andamentos possíveis. */
  const lowConfidence = $derived(!!suggestion && suggestion.confidence < bpmPref.confidence);
  const alternatives = $derived(
    suggestion?.alternatives_json ? (JSON.parse(suggestion.alternatives_json) as [number, number][]) : [],
  );
  /** O preparo automático ainda está calculando algo desta faixa (e ainda não há o que mostrar). */
  const preparing = $derived(!!row && gar.preparing.includes(row.id));
  const analyzingGenre = $derived(preparing && !(row?.genre && row.genre_state === 'confirmed'));
  const analyzingBpm = $derived(preparing && row?.bpm == null && !suggestion);
  const progress = $derived(gar.queue.length ? (gar.index + 1) / gar.queue.length : 0);
  const summary = $derived(gar.summary ? summarize() : null);
  /** Números da sessão para o painel lateral. */
  const live = $derived(panel ? summarize() : null);

  const RATING_KEYS = ['KeyQ', 'KeyW', 'KeyE', 'KeyR', 'KeyT'];

  async function pickGenre(name: string): Promise<void> {
    picking = false;
    await setGenre(name);
  }

  /** Espaço toca/pausa mesmo com um botão em foco: impede o "clique" do botão ao soltar a tecla. */
  function onkeyup(e: KeyboardEvent): void {
    if (!summary && e.code === 'Space' && (e.target as HTMLElement | null)?.tagName !== 'INPUT') e.preventDefault();
  }

  function onkeydown(e: KeyboardEvent): void {
    if (summary) return;
    if (e.key === 'Escape' && menu) {
      menu = null;
      return;
    }
    if (e.key === 'Escape' && openFamily) {
      openFamily = null;
      return;
    }
    const typing = ['INPUT', 'SELECT', 'TEXTAREA'].includes((e.target as HTMLElement | null)?.tagName ?? '');
    if (typing) {
      if (e.key === 'Escape') picking = false;
      return;
    }
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.code === 'KeyZ') {
      e.preventDefault();
      void undoLast();
      return;
    }
    if (mod || e.altKey) return;

    const digit = /^Digit([0-9])$/.exec(e.code)?.[1];
    if (digit !== undefined && e.shiftKey && Number(digit) <= 5) return void setRating(Number(digit));
    if (digit !== undefined && !e.shiftKey && Number(digit) >= 1) {
      const g = (openFamily ? familyStyles : favorites.slice(0, FAV_VISIBLE))[Number(digit) - 1];
      if (g) (openFamily ? pickStyle : pickTop)(g);
      return;
    }
    if (e.code === 'KeyF' && openFamily) return pickOnlyFamily();
    if (isFirstBeatKey(e)) {
      e.preventDefault();
      return void setFirstBeat();
    }
    if (isFirstBeatKeepGridKey(e)) {
      e.preventDefault();
      return void setFirstBeat(true);
    }
    const star = RATING_KEYS.indexOf(e.code);
    if (star >= 0) return void setRating(star + 1);

    switch (e.code) {
      case 'Enter':
      case 'ArrowDown':
        e.preventDefault();
        return next();
      case 'ArrowUp':
        e.preventDefault();
        return prev();
      case 'ArrowRight':
        e.preventDefault();
        return jumpBars(1);
      case 'ArrowLeft':
        e.preventDefault();
        return jumpBars(-1);
      case 'Space':
        e.preventDefault();
        return void togglePlay();
      case 'Backspace':
        e.preventDefault();
        return void undoLast();
      case 'KeyX':
        return void toggleRemove();
      case 'KeyA':
        return void acceptSuggestion();
      case 'KeyS':
        return void acceptGenreSuggestion();
      case 'KeyG':
        e.preventDefault();
        picking = true;
        return;
      case 'KeyB':
        return void (suggestion ? redetectBpm(bpmRange) : detectBpm(bpmRange));
      case 'KeyD':
        return jumpToPreview();
      case 'KeyC':
        return void addMemoryCue();
      case 'Home':
        return jumpToStart();
    }
  }

  function minutes(ms: number | null): string {
    if (ms == null) return '';
    const s = Math.round(ms / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  }

  const meta = $derived(
    row
      ? [
          row.bpm != null ? `${row.bpm.toFixed(0)} BPM` : null,
          row.key,
          minutes(row.duration_ms),
          row.format.toUpperCase() + (row.format === 'mp3' && row.bitrate ? ` ${row.bitrate}` : ''),
          row.year,
        ]
          .filter(Boolean)
          .join(' · ')
      : '',
  );

  function finish(): void {
    leave();
    go('library');
  }
</script>

<svelte:window {onkeydown} {onkeyup} onclick={onwindowclick} />

<AppShell active="garimpo">
  <div class="wrap">
    <div class="main">
      <!-- Sessão: filtro, opções e progresso. A configuração fica toda em "Opções". -->
      <header class="bar">
        <GenreModeSwitch active="garimpo" />
        <label class="filter">
          {t('gar-filter')}
          <select value={gar.filter} onchange={(e) => setFilter(e.currentTarget.value as Filter)}>
            {#each FILTERS as f (f)}<option value={f}>{t(`gar-filter-${f}`)}</option>{/each}
          </select>
        </label>
        <div class="anchor" data-pop>
          <button class="pill" aria-haspopup="true" aria-expanded={menu === 'options'} onclick={() => toggleMenu('options')}>
            <Icon name="settings" size={14} />{t('gar-options')}<Icon name="down" size={12} />
          </button>
          {#if menu === 'options'}
            <div class="pop options" role="group" aria-label={t('gar-options')}>
              <span class="label">{t('gar-options-title')}</span>
              <label class="opt">
                <input type="checkbox" checked={gar.autoplay} onchange={(e) => setAutoplay(e.currentTarget.checked)} />
                <span><b>{t('gar-autoplay')}</b><small>{t('gar-autoplay-hint')}</small></span>
              </label>
              <label class="opt">
                <input type="checkbox" checked={gar.autoSuggest} onchange={(e) => setAutoSuggest(e.currentTarget.checked)} />
                <span><b>{t('gar-auto-suggest')}</b><small>{t('gar-auto-suggest-hint')}</small></span>
              </label>
              <label class="opt">
                <input type="checkbox" checked={gar.learn} onchange={(e) => setLearn(e.currentTarget.checked)} />
                <span><b>{t('gar-learn')}</b><small>{t('gar-learn-hint')}</small></span>
              </label>
              <label class="opt">
                <input type="checkbox" checked={gar.shuffle} onchange={(e) => setShuffle(e.currentTarget.checked)} />
                <span><b>{t('gar-shuffle')}</b><small>{t('gar-shuffle-hint')}</small></span>
              </label>
              <label class="opt">
                <input type="checkbox" checked={gar.showMarked} onchange={(e) => setShowMarked(e.currentTarget.checked)} />
                <span><b>{t('gar-show-marked')}</b><small>{t('gar-show-marked-hint')}</small></span>
              </label>
            </div>
          {/if}
        </div>
        <div class="anchor" data-pop>
          <button class="pill" class:on={refineCount() > 0} aria-haspopup="true" aria-expanded={menu === 'filters'} onclick={openFilters}>
            <Icon name="search" size={14} />{t('gar-filters')}
            {#if refineCount() > 0}<span class="badge num">{refineCount()}</span>{/if}
            <Icon name="down" size={12} />
          </button>
          {#if menu === 'filters'}
            <div class="pop filters" role="dialog" aria-label={t('gar-filters-title')}>
              <div class="fhead">
                <span class="label">{t('gar-filters-title')}</span>
                {#if refineCount() > 0}<button class="link" onclick={clearRefine}>{t('gar-f-clear')}</button>{/if}
              </div>
              <p class="fhint">{t('gar-f-hint')}</p>

              <div class="fgroup">
                <span class="label">{t('gar-f-genres')}</span>
                <input class="search" autocomplete="off" placeholder={t('gar-f-genre-search')} bind:value={genreText} />
                <div class="fchips">
                  {#each shownGenres as g (g.id)}
                    <button class="chip small" class:on={refine.genres.includes(g.id)} aria-pressed={refine.genres.includes(g.id)} onclick={() => toggleRefine('genres', g.id)}>
                      <i style:background={g.color}></i>{g.name}<span class="dim num">{g.tracks}</span>
                    </button>
                  {:else}
                    <span class="dim">{t('gar-f-no-genre')}</span>
                  {/each}
                  {#if !genreText.trim() && (hiddenGenres > 0 || genresOpen)}
                    <button class="link" aria-expanded={genresOpen} onclick={toggleGenresOpen}>
                      {genresOpen ? t('genres-less') : t('genres-more', { count: hiddenGenres })}
                    </button>
                  {/if}
                </div>
              </div>

              <div class="fgroup">
                <span class="label">{t('field-rating')}</span>
                <div class="fchips">
                  <button class="chip small" class:on={refine.ratings.includes(0)} aria-pressed={refine.ratings.includes(0)} onclick={() => toggleRefine('ratings', 0)}>{t('gar-filter-no-rating')}</button>
                  {#each [1, 2, 3, 4, 5] as n (n)}
                    <button class="chip small" class:on={refine.ratings.includes(n)} aria-pressed={refine.ratings.includes(n)} aria-label="{n} ★" onclick={() => toggleRefine('ratings', n)}>
                      <span class="stars-label">{'★'.repeat(n)}</span>
                    </button>
                  {/each}
                </div>
              </div>

              <div class="fgroup">
                <span class="label">{t('gar-f-bpm')}</span>
                <div class="fchips">
                  {#each BPM_PRESETS as r (r[0])}
                    <button class="chip small" class:on={refine.bpm.some((x) => sameRange(x, r))} aria-pressed={refine.bpm.some((x) => sameRange(x, r))} onclick={() => toggleRefine('bpm', r)}>
                      <span class="num">{r[0]}–{r[1]}</span>
                    </button>
                  {/each}
                  {#each refine.bpm.filter((x) => !BPM_PRESETS.some((p) => sameRange(p, x))) as r (r[0] + '-' + r[1])}
                    <button class="chip small on" aria-label={t('gar-f-remove')} onclick={() => toggleRefine('bpm', r)}>
                      <span class="num">{r[0]}–{r[1]}</span><Icon name="x" size={11} />
                    </button>
                  {/each}
                </div>
                <div class="custom">
                  <input class="num" inputmode="decimal" autocomplete="off" placeholder="mín" aria-label={t('gar-f-min')} bind:value={customMin} onkeydown={(e) => e.key === 'Enter' && addCustomRange()} />
                  <span>–</span>
                  <input class="num" inputmode="decimal" autocomplete="off" placeholder="máx" aria-label={t('gar-f-max')} bind:value={customMax} onkeydown={(e) => e.key === 'Enter' && addCustomRange()} />
                  <button class="link" onclick={addCustomRange}>{t('gar-f-add')}</button>
                </div>
              </div>

              <div class="fgroup">
                <span class="label">{t('gar-f-folder')}</span>
                <select value={folderValue} aria-label={t('gar-f-folder')} onchange={(e) => pickFolder(e.currentTarget.value)}>
                  <option value="">{t('gar-f-all-folders')}</option>
                  {#each folderOptions as o (o.value)}
                    <option value={o.value}>{'\u2003'.repeat(o.depth)}{o.label}</option>
                  {/each}
                </select>
              </div>

              <div class="fgroup">
                <span class="label">{t('gar-f-artists')}</span>
                {#if refine.artists.length}
                  <div class="fchips">
                    {#each refine.artists as a (a)}
                      <button class="chip small on" aria-label="{t('gar-f-remove')}: {a}" onclick={() => toggleRefine('artists', a)}>{a}<Icon name="x" size={11} /></button>
                    {/each}
                  </div>
                {/if}
                <input class="search" autocomplete="off" placeholder={t('gar-f-artist-search')} bind:value={artistText} oninput={searchArtists} />
                <div class="artists">
                  {#each artistResults.filter((a) => !refine.artists.some((x) => x.toLowerCase() === a.name.toLowerCase())) as a (a.name)}
                    <button class="chip small" onclick={() => toggleRefine('artists', a.name)}>{a.name}<span class="dim num">{a.tracks}</span></button>
                  {/each}
                </div>
              </div>
            </div>
          {/if}
        </div>
        <span class="count num">{gar.queue.length ? gar.index + 1 : 0} / {gar.queue.length}</span>
        <progress max="1" value={progress}></progress>
        <Button kind="ghost" onclick={() => (gar.summary = true)}>{t('gar-finish')}</Button>
        <button
          class="pill sq"
          class:on={panel}
          aria-pressed={panel}
          aria-label={t('gar-panel')}
          title={t('gar-panel')}
          onclick={togglePanel}
        ><Icon name="panelRight" size={15} /></button>
      </header>

      {#if refineCount() > 0}
        <div class="active" role="group" aria-label={t('gar-filters-title')}>
          {#each refine.genres as id (id)}
            <button class="chip small on" onclick={() => toggleRefine('genres', id)}>{t('gar-f-genres')}: {genreName(id)}<Icon name="x" size={11} /></button>
          {/each}
          {#each refine.ratings as n (n)}
            <button class="chip small on" onclick={() => toggleRefine('ratings', n)}>{n === 0 ? t('gar-filter-no-rating') : '★'.repeat(n)}<Icon name="x" size={11} /></button>
          {/each}
          {#each refine.bpm as r (r[0] + '-' + r[1])}
            <button class="chip small on" onclick={() => toggleRefine('bpm', r)}>{bpmLabel(r)}<Icon name="x" size={11} /></button>
          {/each}
          {#if refine.folder}
            <button class="chip small on" onclick={() => setRefineFolder(null)}>{t('gar-f-folder')}: {folderName}<Icon name="x" size={11} /></button>
          {/if}
          {#each refine.artists as a (a)}
            <button class="chip small on" onclick={() => toggleRefine('artists', a)}>{a}<Icon name="x" size={11} /></button>
          {/each}
          <button class="link" onclick={clearRefine}>{t('gar-f-clear')}</button>
        </div>
      {/if}

      <div class="scroll">
        {#if gar.loading}
          <p class="msg">{t('gar-loading')}</p>
        {:else if !row}
          <p class="msg">{t('gar-empty')}</p>
        {:else}
          {@const gsug = row.genre && row.genre_state === 'confirmed' ? undefined : genreSuggestionFor(row.id)}
          <div class="col">
            <!-- A faixa: capa pequena e identificação numa linha só -->
            <div class="track">
              <div class="cover" style:--g={row.genre_color ?? 'var(--surface-3)'}>
                <Icon name="music" size={30} />
                {#if row.review}<span class="flag" title={t('gar-marked')}><Icon name="trash" size={11} /></span>{/if}
              </div>
              <div class="ident">
                <h2>{row.title ?? row.rel_path.split('/').pop()}</h2>
                {#if row.artist}<p class="artist">{row.artist}</p>{/if}
                <p class="meta num">{meta}</p>
              </div>
              {#if row.review}<span class="marked"><Icon name="trash" size={13} />{t('gar-marked')}</span>{/if}
            </div>

            <WaveformPanel {row} keys={false} />

            <!-- Classificar: nota, gênero e BPM em três linhas -->
            <section class="classify">
              <div class="line">
                <span class="label">{t('field-rating')}</span>
                <div class="content">
                  <Stars size={28} value={row.rating} onchange={(n) => setRating(n)} />
                  <span class="hint">{t('gar-rating-hint')}</span>
                </div>
              </div>

              <div class="line">
                <span class="label">{t('field-genre')}</span>
                <div class="content wrap-chips">
                  {#if openFamily}
                    <!-- Segundo toque: os estilos da família escolhida. -->
                    <button class="chip small" onclick={() => (openFamily = null)}>‹ {t('gar-family-back')}</button>
                    <span class="stepname"><i style:background={openFamily.color}></i>{t('gar-family-step', { family: openFamily.name })}</span>
                    {#each familyStyles as g, i (g.id)}
                      <button class="chip" class:on={row.genre === g.name} onclick={() => pickStyle(g)}>
                        {#if i < 9}<kbd>{i + 1}</kbd>{/if}<i style:background={g.color}></i>{shown(g.name)}
                      </button>
                    {/each}
                    <button class="chip plus" onclick={pickOnlyFamily}><kbd>F</kbd>{t('gar-family-only', { family: openFamily.name })}</button>
                  {:else}
                    {#if row.genre && !favorites.some((g) => chipOn(g))}
                      <span class="chip on static"><i style:background={row.genre_color ?? 'var(--text-dim)'}></i>{labelOf(row.genre)}</span>
                    {/if}
                    {#each shownFavorites as g, i (g.id)}
                      <button class="chip" class:on={chipOn(g)} onclick={() => pickTop(g)}>
                        {#if i < FAV_VISIBLE}<kbd>{i + 1}</kbd>{/if}<i style:background={g.color}></i>{g.name}
                        {#if styleCount(g) > 0}<span class="nstyles">· {t('gar-family-styles', { count: styleCount(g) })} ›</span>{/if}
                      </button>
                    {/each}
                    {#if hiddenFavorites > 0}
                      <button class="chip plus" aria-expanded={favOpen} onclick={toggleFavOpen}>
                        {favOpen ? t('genres-less') : t('genres-more', { count: hiddenFavorites })}
                      </button>
                    {/if}
                  {/if}
                  {#if !picking}
                    <button class="chip plus" onclick={() => (picking = true)}>+ {t('gar-new-genre')} <kbd>G</kbd></button>
                  {:else}
                    <GenrePicker genres={lib.genres} onpick={pickGenre} oncancel={() => (picking = false)} />
                  {/if}
                </div>
              </div>
              <!-- Faixa fixa de sugestão: altura reservada, então nada pula entre uma faixa e outra. -->
              <div class="line sugline">
                <span class="label">{t('gar-genre-sug-label')}</span>
                <div class="content wrap-chips sugslot">
                  {#if gsug}
                    <button
                      class="chip sugmain"
                      title={row.genre
                        ? t('genre-sug-swap-hint', { current: row.genre, percent: Math.round(gsug.confidence * 100) })
                        : t('genre-sug-hint', { percent: Math.round(gsug.confidence * 100) })}
                      onclick={acceptGenreSuggestion}
                    >
                      <Icon name="sparkle" size={13} />{labelOf(suggestionText(gsug))}
                      <span class="num conf">{Math.round(gsug.confidence * 100)}%</span><kbd>S</kbd>
                    </button>
                    <!-- Os outros mais prováveis: um toque escolhe o gênero (e já vale como confirmado). -->
                    {#each genreChoices(gsug).slice(1) as alt (alt.name)}
                      <button class="chip small altchip" title={t('gar-genre-alt-hint', { name: alt.name, percent: Math.round(alt.confidence * 100) })} onclick={() => setGenre(alt.name)}>
                        {labelOf(alt.name)}
                        <span class="num conf">{Math.round(alt.confidence * 100)}%</span>
                      </button>
                    {/each}
                    <button class="chip small" aria-label={t('genre-sug-reject')} title={t('genre-sug-reject')} onclick={() => rejectSuggestions([gsug.id])}>
                      <Icon name="x" size={11} />
                    </button>
                  {:else if analyzingGenre}
                    <span class="detecting" role="status"><i class="spin"></i>{t('gar-genre-analyzing')}</span>
                  {:else}
                    <span class="dim nosug">{t('gar-genre-no-sug')}</span>
                  {/if}
                  {#if row.genre && row.genre_state !== 'confirmed'}
                    <!-- Gênero que ninguém confirmou ainda: não ensina o módulo (spec §11.2.2). -->
                    <span class="gstate" class:dbt={row.genre_state === 'doubtful'} title={t(`genre-state-${row.genre_state}-hint`)}>
                      {t(`genre-state-${row.genre_state}`)}
                    </span>
                    <button class="chip small okchip" title={t('genre-confirm-hint')} onclick={confirmGenre}>
                      <Icon name="check" size={12} stroke={2.5} />{t('genre-confirm')}
                    </button>
                    {#if row.genre_state !== 'doubtful'}
                      <button class="chip small" title={t('genre-doubt-hint')} onclick={doubtGenre}>{t('genre-doubt')}</button>
                    {/if}
                  {/if}
                </div>
              </div>

              <div class="line">
                <span class="label">{t('field-bpm')}</span>
                <div class="content col2">
                  <div class="bpmline">
                    {#if row.bpm != null || !suggestion}
                      {#key row.id + ':' + (row.bpm ?? '')}
                        <span class="bpmbox">
                          <input
                            class="num"
                            inputmode="decimal"
                            autocomplete="off"
                            value={row.bpm != null ? row.bpm.toFixed(2) : ''}
                            placeholder={t('gar-bpm-placeholder')}
                            aria-label={t('field-bpm')}
                            onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
                            onblur={(e) => setBpm(e.currentTarget.value)}
                          />
                          <span class="unit">BPM</span>
                        </span>
                      {/key}
                    {/if}

                    {#if lib.bpmJob || analyzingBpm}
                      <span class="detecting" role="status"><i class="spin"></i>{t('gar-bpm-detecting')}</span>
                    {:else}
                      {#if suggestion}
                        <span class="sugbox" class:low={lowConfidence}>
                          <Icon name="sparkle" size={14} />
                          <span class="num val">{Number(suggestion.value_json).toFixed(2)}</span>
                          <span class="unit">BPM</span>
                          <span class="num conf">{Math.round(suggestion.confidence * 100)}%</span>
                        </span>
                        <button class="okbtn" aria-label={t('bpm-accept')} title="{t('bpm-accept')} (A)" onclick={acceptSuggestion}>
                          <Icon name="check" size={16} stroke={2.4} />
                        </button>
                      {/if}
                      <span class="split" data-pop>
                        <button class="act" title={suggestion ? t('gar-bpm-redetect-hint') : undefined} onclick={() => (suggestion ? redetectBpm(bpmRange) : detectBpm(bpmRange))}>
                          <Icon name={suggestion ? 'reset' : 'waveform'} size={14} />
                          {suggestion ? t('gar-bpm-redetect-short') : t('gar-bpm-detect')}
                          <kbd>B</kbd>
                        </button>
                        <button class="chev" aria-haspopup="true" aria-expanded={menu === 'range'} aria-label={t('bpm-range')} title={t('bpm-range')} onclick={() => toggleMenu('range')}>
                          <Icon name="down" size={12} />
                        </button>
                        {#if menu === 'range'}
                          <div class="pop range" role="radiogroup" aria-label={t('bpm-range')}>
                            <span class="label">{t('bpm-range')}</span>
                            {#each Object.keys(bpmRanges) as r (r)}
                              <label class="radio" class:on={bpmRange === r}>
                                <input type="radio" name="gar-bpm-range" value={r} bind:group={bpmRange} />
                                {t(`bpm-range-${r}`)}
                              </label>
                            {/each}
                          </div>
                        {/if}
                      </span>
                    {/if}
                  </div>

                  {#if suggestion && lowConfidence && alternatives.length && !lib.bpmJob}
                    <div class="alts">
                      <span class="label">{t('gar-bpm-alternatives')}</span>
                      {#each alternatives as alt (alt[0])}
                        <button class="chip small" onclick={() => acceptAlternative(alt[0])}>
                          <span class="num">{alt[0].toFixed(0)}</span><span class="unit">BPM</span><span class="num dim">{Math.round(alt[1] * 100)}%</span>
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              </div>
            </section>

            <div class="actions">
              <Button kind="ghost" icon="undo" onclick={undoLast}>{t('gar-undo')}</Button>
              <Button kind="ghost" icon="trash" onclick={toggleRemove}>{row.review ? t('gar-unmark') : t('gar-mark')}</Button>
              <Button kind="ghost" onclick={next}>{t('gar-skip')}</Button>
              <Button kind="primary" icon="check" onclick={next}>{t('gar-next-button')}</Button>
            </div>

            <div class="foot">
              {#if nextRow()}
                <span class="label">{t('gar-next')}</span>
                <b>{nextRow()?.title ?? nextRow()?.rel_path.split('/').pop()}</b>
                <span class="muted">{nextRow()?.artist ?? ''}</span>
              {/if}
              <span class="anchor" data-pop style="margin-left:auto">
                <button class="pill small" aria-haspopup="true" aria-expanded={menu === 'keys'} onclick={() => toggleMenu('keys')}>
                  <Icon name="help" size={13} />{t('gar-shortcuts')}
                </button>
                {#if menu === 'keys'}
                  <div class="pop keys" role="dialog" aria-label={t('gar-shortcuts')}>
                    <span class="label">{t('gar-shortcuts')}</span>
                    <p>{t('gar-keys')}</p>
                  </div>
                {/if}
              </span>
            </div>
          </div>
        {/if}
      </div>
    </div>

    <!-- Painel da sessão: fica fora do caminho até ser chamado -->
    {#if panel}
      <aside class="side" aria-label={t('gar-session')}>
        <div class="box">
          <h3>{t('gar-session')}</h3>
          {#if live}
            <dl>
              <div><dt>{t('gar-sum-visited')}</dt><dd class="num">{live.visited}</dd></div>
              <div><dt>{t('gar-sum-genres')}</dt><dd class="num">{live.genres}</dd></div>
              <div><dt>{t('gar-sum-rated')}</dt><dd class="num">{live.rated}</dd></div>
              <div><dt>{t('gar-sum-removed')}</dt><dd class="num">{live.removed}</dd></div>
              <div><dt>{t('gar-sum-per-track')}</dt><dd class="num">{live.perTrack}s</dd></div>
            </dl>
            {#if live.byGenre.length}
              <h4>{t('gar-sum-by-genre')}</h4>
              <ul class="bygenre">{#each live.byGenre.slice(0, 6) as [g, n] (g)}<li><span>{g}</span><b class="num">{n}</b></li>{/each}</ul>
            {/if}
          {/if}
        </div>
      </aside>
    {/if}

    {#if summary}
      <div class="backdrop" role="presentation">
        <div class="dialog" role="dialog" aria-modal="true" aria-label={t('gar-summary')}>
          <h2>{t('gar-summary')}</h2>
          <div class="grid">
            <div><strong class="num">{summary.visited}</strong><span>{t('gar-sum-visited')}</span></div>
            <div><strong class="num">{summary.genres}</strong><span>{t('gar-sum-genres')}</span></div>
            <div><strong class="num">{summary.rated}</strong><span>{t('gar-sum-rated')}</span></div>
            <div><strong class="num">{summary.removed}</strong><span>{t('gar-sum-removed')}</span></div>
            <div><strong class="num">{fmt.duration(summary.seconds)}</strong><span>{t('gar-sum-time')}</span></div>
            <div><strong class="num">{summary.perTrack}s</strong><span>{t('gar-sum-per-track')}</span></div>
          </div>
          {#if summary.byGenre.length}
            <h3>{t('gar-sum-by-genre')}</h3>
            <ul>{#each summary.byGenre as [g, n] (g)}<li><span>{g}</span><b class="num">{n}</b></li>{/each}</ul>
          {/if}
          {#if summary.rated}
            <h3>{t('gar-sum-by-stars')}</h3>
            <ul class="stars">
              {#each summary.byStars.slice(1) as n, i (i)}<li><span>{'★'.repeat(i + 1)}</span><b class="num">{n}</b></li>{/each}
            </ul>
          {/if}
          <footer>
            <Button kind="ghost" onclick={() => (gar.summary = false)}>{t('gar-continue')}</Button>
            <Button kind="primary" onclick={finish}>{t('gar-back-library')}</Button>
          </footer>
        </div>
      </div>
    {/if}
  </div>
</AppShell>



<style>
  .wrap {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 52px;
    padding: 0 24px;
    border-bottom: 1px solid var(--border);
  }
  .filter {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-dim);
    font-size: 12.5px;
  }
  .filter select {
    height: 30px;
    padding: 0 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .anchor {
    position: relative;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .pill:hover,
  .pill.on,
  .pill[aria-expanded='true'] {
    border-color: var(--accent);
  }
  .pill.sq {
    width: 36px;
    padding: 0;
    justify-content: center;
    color: var(--text-muted);
  }
  .pill.small {
    height: 26px;
    padding: 0 10px;
    font-size: 12px;
    color: var(--text-muted);
    border-radius: 6px;
  }
  .count {
    margin-left: auto;
    font-size: 14px;
    font-weight: 600;
  }
  .bar progress {
    width: 140px;
    height: 6px;
    accent-color: var(--accent);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .msg {
    margin: 100px 0;
    text-align: center;
    color: var(--text-dim);
  }
  .col {
    width: min(760px, 100%);
    margin: 0 auto;
    padding: 24px 28px 28px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .col > :global(*) {
    flex-shrink: 0;
  }

  /* Faixa */
  .track {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .cover {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    border-radius: 10px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--g) 70%, var(--bg)), var(--surface-2));
    color: color-mix(in srgb, var(--g) 40%, white);
  }
  .flag {
    position: absolute;
    top: -4px;
    right: -4px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--danger);
    color: white;
  }
  .ident {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  h2 {
    margin: 0;
    font-size: 22px;
    line-height: 28px;
    overflow-wrap: anywhere;
  }
  .artist {
    margin: 0;
    color: var(--text-muted);
    font-size: 14px;
  }
  .meta {
    margin: 0;
    color: var(--text-dim);
    font-size: 11.5px;
  }
  .marked {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--danger) 18%, transparent);
    color: var(--danger);
    font-size: 11.5px;
    font-weight: 600;
  }

  /* Classificar */
  .classify {
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .line {
    display: grid;
    grid-template-columns: 88px 1fr;
    align-items: start;
    padding: 16px 24px;
  }
  .line + .line {
    border-top: 1px solid var(--border);
  }
  .line > .label {
    padding-top: 9px;
  }
  /* A faixa de sugestão é parte do bloco Gênero: sem divisória, colada nele. */
  .line.sugline {
    border-top: 0;
    padding-top: 0;
  }
  .line.sugline > .label {
    padding-top: 9px;
  }
  .content {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .content.wrap-chips {
    flex-wrap: wrap;
    gap: 8px;
  }
  .content.col2 {
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }
  .label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .hint {
    margin-left: auto;
    color: var(--text-dim);
    font: 11px var(--font-mono);
    letter-spacing: 1px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
  }
  .chip.static {
    cursor: default;
  }
  .chip i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .chip:hover,
  .chip.on {
    border-color: var(--accent);
  }
  .chip.on {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .chip.plus {
    background: transparent;
    border-style: dashed;
    color: var(--text-muted);
  }
  .chip.small {
    height: 28px;
    gap: 6px;
  }
  .chip.okchip {
    color: var(--accent);
  }
  .chip.altchip {
    color: var(--text-muted);
    border-style: dashed;
  }
  .chip.altchip:hover {
    color: var(--text);
  }
  .chip.sugmain {
    height: 34px;
    padding: 0 16px;
    color: var(--accent);
    font-weight: 700;
    font-size: 13.5px;
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .chip.sugmain:hover {
    background: color-mix(in srgb, var(--accent) 24%, transparent);
  }
  .sugslot {
    min-height: 34px;
    align-items: center;
  }
  .nosug {
    font-size: 12.5px;
    font-style: italic;
  }
  .stepname {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    font-weight: 600;
  }
  .stepname i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .nstyles {
    color: var(--text-dim);
    font-size: 11px;
  }
  .gstate {
    color: var(--text-dim);
    font-size: 11px;
    font-weight: 600;
  }
  .gstate.dbt {
    color: var(--warning);
  }
  kbd {
    padding: 0 5px;
    min-width: 18px;
    text-align: center;
    background: var(--surface-3);
    border-radius: 4px;
    color: var(--text-muted);
    font: 10.5px var(--font-mono);
  }
  .dim {
    color: var(--text-dim);
    font-size: 11px;
  }
  .unit {
    color: var(--text-dim);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.5px;
  }

  /* BPM */
  .bpmline {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .bpmbox,
  .sugbox {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 14px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .bpmbox input {
    width: 72px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text);
    font-size: 14px;
    font-weight: 500;
    user-select: text;
  }
  .bpmbox input:focus {
    outline: none;
  }
  .bpmbox:focus-within {
    border-color: var(--accent);
  }
  .sugbox {
    color: var(--accent);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .sugbox .val {
    color: var(--text);
    font-size: 14px;
    font-weight: 500;
  }
  .sugbox .conf {
    font-size: 12px;
    font-weight: 600;
  }
  .sugbox.low .conf {
    color: var(--warning);
  }
  .okbtn {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    background: var(--accent);
    border: 0;
    border-radius: var(--radius-md);
    color: var(--accent-contrast);
    cursor: pointer;
  }
  .split {
    position: relative;
    display: inline-flex;
  }
  .split .act,
  .split .chev {
    height: 34px;
    background: transparent;
    border: 1px solid var(--border);
    color: var(--text-muted);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .split .act {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    border-radius: var(--radius-md) 0 0 var(--radius-md);
  }
  .split .chev {
    display: grid;
    place-items: center;
    width: 28px;
    border-left: 0;
    border-radius: 0 var(--radius-md) var(--radius-md) 0;
  }
  .split .act:hover,
  .split .chev:hover {
    color: var(--text);
    border-color: var(--accent);
  }
  .alts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    max-width: 100%;
  }
  .alts .label {
    margin-right: 4px;
    white-space: nowrap;
  }
  .detecting {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
  }
  .spin {
    width: 12px;
    height: 12px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: gar-spin 0.8s linear infinite;
  }
  @keyframes gar-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation-duration: 3s;
    }
  }

  /* Menus flutuantes */
  .pop {
    position: absolute;
    z-index: 30;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 14px 16px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.55);
  }
  .pop.options {
    top: calc(100% + 8px);
    left: 0;
    width: 300px;
  }
  .pop.range {
    bottom: calc(100% + 8px);
    left: 0;
    width: 250px;
  }
  .pop.keys {
    bottom: calc(100% + 8px);
    right: 0;
    width: 340px;
  }
  .pop.keys p {
    margin: 6px 0 0;
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.7;
  }
  .opt {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 8px 0;
    cursor: pointer;
  }
  .opt input {
    margin: 2px 0 0;
    accent-color: var(--accent);
  }
  .opt b {
    display: block;
    font-weight: 500;
  }
  .opt small {
    display: block;
    margin-top: 2px;
    color: var(--text-dim);
    font-size: 11px;
  }
  .radio {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 28px;
    color: var(--text-muted);
    cursor: pointer;
  }
  .radio.on {
    color: var(--text);
  }
  .radio input {
    accent-color: var(--accent);
  }

  /* Filtros avançados */
  .badge {
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    display: inline-grid;
    place-items: center;
    border-radius: 9px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 11px;
    font-weight: 700;
  }
  .pop.filters {
    top: calc(100% + 8px);
    left: 0;
    width: 480px;
    max-width: calc(100vw - 32px);
    max-height: min(70vh, 640px);
    overflow-y: auto;
    gap: 0;
  }
  .fhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .fhint {
    margin: 4px 0 8px;
    color: var(--text-dim);
    font-size: 11px;
  }
  .fgroup {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 0;
    border-top: 1px solid var(--border);
  }
  .fchips,
  .artists {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .artists {
    max-height: 120px;
    overflow-y: auto;
  }
  .fgroup select,
  .fgroup .search,
  .custom input {
    height: 30px;
    padding: 0 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .fgroup .search:focus,
  .custom input:focus {
    outline: none;
    border-color: var(--accent);
  }
  .custom {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .custom input {
    width: 74px;
  }
  .stars-label {
    color: var(--warning);
    letter-spacing: 1px;
  }
  .link {
    padding: 0;
    background: none;
    border: 0;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .active {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 8px 24px;
    border-bottom: 1px solid var(--border);
  }

  /* Ações e rodapé */
  .actions {
    display: flex;
    justify-content: center;
    gap: 8px;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--text-muted);
    font-size: 12.5px;
  }
  .foot b {
    font-weight: 500;
    color: var(--text);
  }
  .muted {
    color: var(--text-dim);
  }

  /* Painel lateral */
  .side {
    flex: none;
    width: 300px;
    padding: 16px;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
    overflow-y: auto;
  }
  .box {
    padding: 16px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .side h3 {
    margin: 0 0 10px;
    font-size: 13px;
  }
  .side h4 {
    margin: 16px 0 6px;
    font-size: 10px;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  dl {
    margin: 0;
  }
  dl div {
    display: flex;
    justify-content: space-between;
    padding: 4px 0;
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    color: var(--text);
  }

  /* Resumo final */
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.6);
    z-index: 40;
  }
  .dialog {
    width: 460px;
    padding: 22px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.6);
  }
  .dialog h2 {
    margin: 0 0 14px;
    font-size: 16px;
  }
  .dialog h3 {
    margin: 14px 0 6px;
    font-size: 10.5px;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-dim);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
  }
  .grid div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px;
    background: var(--surface-2);
    border-radius: var(--radius-md);
  }
  .grid strong {
    font-size: 20px;
  }
  .grid span {
    font-size: 11px;
    color: var(--text-muted);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12.5px;
  }
  li {
    display: flex;
    justify-content: space-between;
    padding: 3px 0;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  }
  .stars span {
    color: var(--warning);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
