import type { CalendarEvent, EventInput, EventProposal } from '../../../shared/types';
import { dataDi, due, FUSO, giorniEvento, giornoDi, piuGiorni } from './calendar';
import { SOLITI, type Soliti } from './reminders';
import { formatAddress } from '../core/util';
import { tr } from '../core/language';

/** An event's form, as it's written: here the last day is included. */
export interface Modulo {
  calendarId: string;
  title: string;
  allDay: boolean;
  dal: string;
  alleDa: string;
  al: string;
  alleA: string;
  location: string;
  description: string;
  /** `custom`: a rule born elsewhere, which can only be left as is or replaced. */
  repeat: '' | 'custom' | NonNullable<EventInput['repeat']>;
  repeatUntil: string;
  /** Minutes before the start; negative: after midnight of an all-day event. */
  reminders: number[];
  /** Addresses as written in a message, separated by commas. */
  guests: string;
  /** Mailbox the invitations leave from. */
  from: string;
}
const oraLocale = (d: Date) => `${due(d.getHours())}:${due(d.getMinutes())}`;

export function moduloNuovo(g: string, calendarId: string, adesso = new Date(), alle?: number, soliti: Soliti = SOLITI): Modulo {
  // Today the next full hour is offered; on other days, nine o'clock.
  const h = alle ?? (g === giornoDi(adesso) ? Math.min(23, adesso.getHours() + 1) : 9);
  const fine = h === 23 ? { al: piuGiorni(g, 1), alleA: '00:00' } : { al: g, alleA: `${due(h + 1)}:00` };
  return { calendarId, title: '', allDay: false, dal: g, alleDa: `${due(h)}:00`, ...fine, location: '', description: '', repeat: '', repeatUntil: '', reminders: soliti.timed, guests: '', from: '' };
}
export function moduloDi(e: CalendarEvent): Modulo {
  const base = { calendarId: e.calendarId, title: e.title, allDay: e.allDay, location: e.location, description: e.description, repeat: e.repeat ?? ('' as const), repeatUntil: e.repeatUntil ?? '', reminders: e.reminders, guests: e.guests.map(formatAddress).join(', '), from: '' };
  if (e.allDay) {
    const [dal, al] = giorniEvento(e);
    return { ...base, dal, al, alleDa: '09:00', alleA: '10:00' };
  }
  const [p, u] = [new Date(e.start), new Date(e.end)];
  return { ...base, dal: giornoDi(p), alleDa: oraLocale(p), al: giornoDi(u), alleA: oraLocale(u) };
}
/** What to send to the server, or what's wrong. `prima`: how it was, if the event already exists. */
export function daModulo(m: Modulo, prima?: Modulo): { evento: EventInput } | { errore: string } {
  if (!m.title.trim()) return { errore: tr`Dai un titolo all’evento.` };
  if (!m.dal || !m.al || (!m.allDay && (!m.alleDa || !m.alleA))) return { errore: tr`Mancano la data o l’ora.` };
  const start = m.allDay ? m.dal : new Date(`${m.dal}T${m.alleDa}`).toISOString();
  const end = m.allDay ? piuGiorni(m.al, 1) : new Date(`${m.al}T${m.alleA}`).toISOString();
  if (m.allDay ? m.al < m.dal : end < start) return { errore: tr`La fine viene prima dell’inizio.` };
  // Any occurrence of a series can be opened: if the end comes before the real start the server says so.
  if (!prima?.repeat && m.repeat && m.repeatUntil && m.repeatUntil < m.dal) return { errore: tr`La ripetizione finisce prima di cominciare.` };
  const cambiata = !!prima && (m.repeat !== prima.repeat || (!!m.repeat && m.repeatUntil !== prima.repeatUntil));
  const regola = m.repeat === 'custom' ? '' : m.repeat;
  // What wasn't touched isn't sent: other programs' notices and guests stay as they are.
  const altri = {
    ...((!prima || String(m.reminders) !== String(prima.reminders)) && { reminders: m.reminders }),
    ...((prima ? m.guests.trim() !== prima.guests.trim() : !!m.guests.trim()) && { guests: m.guests.trim() ? [m.guests.trim()] : [], from: m.from }),
  };
  return { evento: { title: m.title.trim(), start, end, allDay: m.allDay, tz: FUSO, location: m.location.trim(), description: m.description.trim(), repeat: regola || null, repeatUntil: (regola && m.repeatUntil) || null, ...(cambiata && m.repeat !== 'custom' && { changeRepeat: true }), ...altri } };
}
/** The form with what a message says; without a day, today and the next hour. */
export function moduloProposto(p: EventProposal, calendarId: string, adesso = new Date(), soliti: Soliti = SOLITI): Modulo {
  const nuovo = moduloNuovo(giornoDi(adesso), calendarId, adesso, undefined, soliti);
  const base = { ...nuovo, title: p.title, location: p.location, description: p.description };
  if (!p.start) return base;
  if (p.allDay) {
    const [dal, al] = giorniEvento(p);
    return { ...base, allDay: true, dal, al, reminders: soliti.allDay };
  }
  const [da, a] = [new Date(p.start), new Date(p.end)];
  return { ...base, dal: giornoDi(da), alleDa: oraLocale(da), al: giornoDi(a), alleA: oraLocale(a) };
}
/** Moving the start moves the end too, so the duration stays. */
export function conInizio(m: Modulo, dal: string, alleDa: string): Modulo {
  if (!dal || !alleDa || !m.dal || !m.al) return { ...m, dal, alleDa };
  const giorni = Math.round((dataDi(dal).getTime() - dataDi(m.dal).getTime()) / 86_400_000);
  if (m.allDay || !m.alleDa || !m.alleA) return { ...m, dal, alleDa, al: piuGiorni(m.al, giorni) };
  const durata = new Date(`${m.al}T${m.alleA}`).getTime() - new Date(`${m.dal}T${m.alleDa}`).getTime();
  const fine = new Date(new Date(`${dal}T${alleDa}`).getTime() + Math.max(0, durata));
  return { ...m, dal, alleDa, al: giornoDi(fine), alleA: oraLocale(fine) };
}
