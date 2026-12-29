import type { CalendarAlerts } from '../../../shared/types';
import { due } from './calendar';
import { tr } from '../core/language';

/** Reminders are minutes before the start; of an all-day event, before its midnight (negative: during the day). */
export type Soliti = Pick<CalendarAlerts, 'timed' | 'allDay'>;
/** Until the user's own are known. */
export const SOLITI: Soliti = { timed: [30], allDay: [900] };

/** As many as the server keeps (format/mod.rs). */
export const MAX_PROMEMORIA = 5;
/** Those that can be chosen. For whole days they're at nine in the morning. */
export const promemoriaOfferti = (allDay: boolean): number[] => (allDay ? [-540, 900, 2340, 9540] : [0, 5, 10, 15, 30, 60, 120, 1440, 2880, 10_080]);
export function nomePromemoria(n: number, allDay: boolean): string {
  if (allDay) {
    const mezzanotte = Math.ceil(n / 1440);
    const alle = `${due(Math.floor((mezzanotte * 1440 - n) / 60))}:${due((mezzanotte * 1440 - n) % 60)}`;
    if (mezzanotte <= 0) return tr`Il giorno stesso alle ${alle}`;
    return mezzanotte === 1 ? tr`Il giorno prima alle ${alle}` : tr`${mezzanotte} giorni prima alle ${alle}`;
  }
  if (n <= 0) return n === 0 ? tr`All'inizio` : tr`${-n} minuti dopo l'inizio`;
  if (n % 1440 === 0) return n === 1440 ? tr`Un giorno prima` : tr`${n / 1440} giorni prima`;
  if (n % 60 === 0) return n === 60 ? tr`Un'ora prima` : tr`${n / 60} ore prima`;
  return n === 1 ? tr`Un minuto prima` : tr`${n} minuti prima`;
}
