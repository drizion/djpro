/** Menus de contexto da biblioteca (protótipo: "Menu de contexto de uma faixa"). */
import { tidy, type MenuItem } from './contextmenu';
import { t, tError } from './i18n';
import { ipc, isIpcError, type TrackRow } from './ipc';
import { dialogs } from './stores/dialogs.svelte';
import {
  analyzeBpm,
  applyEdits,
  confirmGenres,
  genreUnconfirmed,
  isSelected,
  lib,
  selectRow,
  selectedRows,
} from './stores/library.svelte';
import { toast } from './stores/toast.svelte';
import { loadWaveform, playback, togglePlay } from './stores/waveform.svelte';

export function failToast(e: unknown): void {
  toast(isIpcError(e) ? tError(e.code) : tError('desconhecido'), 'error');
}

/** Marca (ou desmarca, se todas já estão marcadas) as faixas para a lista Para revisar/remover. */
export async function toggleReview(rows: TrackRow[]): Promise<void> {
  if (!rows.length) return;
  const mark = !rows.every((r) => r.review);
  await applyEdits([{ field: 'review', value: mark ? '1' : '0' }], rows.map((r) => r.id));
  toast(t(mark ? 'menu-marked-review' : 'menu-unmarked-review', { count: rows.length }));
}

async function play(row: TrackRow): Promise<void> {
  selectRow(row);
  await loadWaveform(row.id);
  if (!playback.playing) await togglePlay();
}

async function reveal(row: TrackRow): Promise<void> {
  try {
    await ipc.trackReveal(row.id);
  } catch (e) {
    failToast(e);
  }
}

/** Menu da linha clicada: age sobre a seleção quando a linha já faz parte dela; senão a seleciona. */
export function trackMenu(row: TrackRow): MenuItem[] {
  if (!isSelected(row.id)) selectRow(row);
  const rows = selectedRows();
  const one = rows.length === 1;
  const missing = row.status === 'missing';
  return tidy([
    { kind: 'header', label: one ? (row.title ?? row.rel_path.split('/').pop() ?? '') : t('menu-tracks', { count: rows.length }) },
    one && { label: t('menu-play'), icon: 'play', primary: true, disabled: missing, run: () => play(row) },
    {
      label: t('menu-similar'),
      icon: 'search',
      run: () => {
        dialogs.similar = rows;
      },
    },
    {
      label: one ? t('menu-reanalyze-bpm') : t('menu-reanalyze-bpm-many', { count: rows.length }),
      icon: 'waveform',
      disabled: !!lib.bpmJob || rows.every((r) => r.status === 'missing'),
      run: () => analyzeBpm('default', rows.filter((r) => r.status !== 'missing').map((r) => r.id)),
    },
    one && { label: t('menu-history'), icon: 'history', shortcut: 'Ctrl+Alt+H', run: () => void (dialogs.history = row) },
    one && { label: t('menu-reveal'), icon: 'folder', disabled: missing, run: () => reveal(row) },
    { kind: 'separator' },
    rows.some(genreUnconfirmed) && {
      label: t('menu-confirm-genre'),
      icon: 'check',
      run: () => confirmGenres(rows.filter(genreUnconfirmed).map((r) => r.id)),
    },
    {
      label: rows.every((r) => r.review) ? t('menu-unmark-review') : t('menu-mark-review'),
      icon: 'trash',
      shortcut: 'X',
      danger: !rows.every((r) => r.review),
      run: () => toggleReview(rows),
    },
  ]);
}
