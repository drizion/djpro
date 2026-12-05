/** Estado do passeio de boas-vindas (passos em `tour.ts`, tela em `components/Tour.svelte`). */
import { TOUR_STEPS, TOUR_VERSION, isSeen } from '../tour';
import { loadTelemetry, setTelemetry, telemetry } from './telemetry.svelte';
import { loadUsage, setUsage, usage } from './usage.svelte';

const KEY = 'djpro.tour.seen';

export const tour = $state<{ active: boolean; index: number; sendReports: boolean; sendUsage: boolean }>({
  active: false,
  index: 0,
  sendReports: true,
  // A pergunta da contagem de uso já vem marcada (como a dos relatórios); o DJ pode desmarcar.
  sendUsage: true,
});

/** Abre o passeio. Chamado na primeira vez que a biblioteca aparece e por Ajustes. */
export async function startTour(): Promise<void> {
  await Promise.all([loadTelemetry(), loadUsage()]);
  tour.index = 0;
  tour.sendReports = telemetry.consent !== 'off';
  tour.sendUsage = usage.consent !== 'off';
  tour.active = true;
}

/** Primeira abertura: mostra uma vez. */
export function maybeStartTour(): void {
  if (tour.active || isSeen(localStorage.getItem(KEY))) return;
  setTimeout(() => void startTour(), 900);
}

/** Grava as escolhas de relatórios e de contagem, se ainda não havia, e marca o passeio como visto. */
export function finishTour(): void {
  localStorage.setItem(KEY, TOUR_VERSION);
  if (telemetry.available && telemetry.consent === 'unset') void setTelemetry(tour.sendReports);
  if (usage.available && usage.consent === 'unset') void setUsage(tour.sendUsage);
  tour.active = false;
}

export function nextStep(): void {
  if (tour.index >= TOUR_STEPS.length - 1) finishTour();
  else tour.index += 1;
}

export function prevStep(): void {
  tour.index = Math.max(0, tour.index - 1);
}
