/** Estado do passeio de boas-vindas (passos em `tour.ts`, tela em `components/Tour.svelte`). */
import { TOUR_STEPS, TOUR_VERSION, isSeen } from '../tour';
import { loadTelemetry, setTelemetry, telemetry } from './telemetry.svelte';

const KEY = 'djpro.tour.seen';

export const tour = $state<{ active: boolean; index: number; sendReports: boolean }>({
  active: false,
  index: 0,
  sendReports: true,
});

/** Abre o passeio. Chamado na primeira vez que a biblioteca aparece e por Ajustes. */
export async function startTour(): Promise<void> {
  await loadTelemetry();
  tour.index = 0;
  tour.sendReports = telemetry.consent !== 'off';
  tour.active = true;
}

/** Primeira abertura: mostra uma vez. */
export function maybeStartTour(): void {
  if (tour.active || isSeen(localStorage.getItem(KEY))) return;
  setTimeout(() => void startTour(), 900);
}

/** Grava a escolha dos relatórios, se ainda não havia uma, e marca o passeio como visto. */
export function finishTour(): void {
  localStorage.setItem(KEY, TOUR_VERSION);
  if (telemetry.available && telemetry.consent === 'unset') void setTelemetry(tour.sendReports);
  tour.active = false;
}

export function nextStep(): void {
  if (tour.index >= TOUR_STEPS.length - 1) finishTour();
  else tour.index += 1;
}

export function prevStep(): void {
  tour.index = Math.max(0, tour.index - 1);
}
