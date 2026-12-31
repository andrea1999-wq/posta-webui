import type { CalendarAlerts } from '../../../shared/types';
import { twoDigits } from './calendar';
import { tr } from '../core/language';

/** Reminders are minutes before the start; of an all-day event, before its midnight (negative: during the day). */
export type UsualAlerts = Pick<CalendarAlerts, 'timed' | 'allDay'>;
/** Until the user's own are known. */
export const USUAL_ALERTS: UsualAlerts = { timed: [30], allDay: [900] };

/** As many as the server keeps (format/mod.rs). */
export const MAX_REMINDERS = 5;
/** Those that can be chosen. For whole days they're at nine in the morning. */
export const offeredReminders = (allDay: boolean): number[] =>
  allDay ? [-540, 900, 2340, 9540] : [0, 5, 10, 15, 30, 60, 120, 1440, 2880, 10_080];
export function reminderName(n: number, allDay: boolean): string {
  if (allDay) {
    const midnight = Math.ceil(n / 1440);
    const time = `${twoDigits(Math.floor((midnight * 1440 - n) / 60))}:${twoDigits((midnight * 1440 - n) % 60)}`;
    if (midnight <= 0) return tr`Il giorno stesso alle ${time}`;
    return midnight === 1 ? tr`Il giorno prima alle ${time}` : tr`${midnight} giorni prima alle ${time}`;
  }
  if (n <= 0) return n === 0 ? tr`All'inizio` : tr`${-n} minuti dopo l'inizio`;
  if (n % 1440 === 0) return n === 1440 ? tr`Un giorno prima` : tr`${n / 1440} giorni prima`;
  if (n % 60 === 0) return n === 60 ? tr`Un'ora prima` : tr`${n / 60} ore prima`;
  return n === 1 ? tr`Un minuto prima` : tr`${n} minuti prima`;
}
