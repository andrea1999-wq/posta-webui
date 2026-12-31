import type { CalendarEvent, EventInput, EventProposal } from '../../../shared/types';
import { dateOf, twoDigits, ZONE, eventDays, dayOf, addDays } from './calendar';
import { USUAL_ALERTS, type UsualAlerts } from './reminders';
import { formatAddress } from '../core/util';
import { tr } from '../core/language';

/** An event's form, as it's written: here the last day is included. */
export interface EventForm {
  calendarId: string;
  title: string;
  allDay: boolean;
  fromDay: string;
  fromHour: string;
  toDay: string;
  toHour: string;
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
const localTime = (d: Date) => `${twoDigits(d.getHours())}:${twoDigits(d.getMinutes())}`;

export function newForm(
  g: string,
  calendarId: string,
  now = new Date(),
  atHour?: number,
  usualAlerts: UsualAlerts = USUAL_ALERTS,
): EventForm {
  // Today the next full hour is offered; on other days, nine o'clock.
  const h = atHour ?? (g === dayOf(now) ? Math.min(23, now.getHours() + 1) : 9);
  const end = h === 23 ? { toDay: addDays(g, 1), toHour: '00:00' } : { toDay: g, toHour: `${twoDigits(h + 1)}:00` };
  return {
    calendarId,
    title: '',
    allDay: false,
    fromDay: g,
    fromHour: `${twoDigits(h)}:00`,
    ...end,
    location: '',
    description: '',
    repeat: '',
    repeatUntil: '',
    reminders: usualAlerts.timed,
    guests: '',
    from: '',
  };
}
export function formOf(e: CalendarEvent): EventForm {
  const base = {
    calendarId: e.calendarId,
    title: e.title,
    allDay: e.allDay,
    location: e.location,
    description: e.description,
    repeat: e.repeat ?? ('' as const),
    repeatUntil: e.repeatUntil ?? '',
    reminders: e.reminders,
    guests: e.guests.map(formatAddress).join(', '),
    from: '',
  };
  if (e.allDay) {
    const [fromDay, toDay] = eventDays(e);
    return { ...base, fromDay, toDay, fromHour: '09:00', toHour: '10:00' };
  }
  const [p, u] = [new Date(e.start), new Date(e.end)];
  return { ...base, fromDay: dayOf(p), fromHour: localTime(p), toDay: dayOf(u), toHour: localTime(u) };
}
/** What to send to the server, or what's wrong. `before`: how it was, if the event already exists. */
export function fromForm(m: EventForm, before?: EventForm): { event: EventInput } | { error: string } {
  if (!m.title.trim()) return { error: tr`Dai un titolo all’evento.` };
  if (!m.fromDay || !m.toDay || (!m.allDay && (!m.fromHour || !m.toHour)))
    return { error: tr`Mancano la data o l’ora.` };
  const start = m.allDay ? m.fromDay : new Date(`${m.fromDay}T${m.fromHour}`).toISOString();
  const end = m.allDay ? addDays(m.toDay, 1) : new Date(`${m.toDay}T${m.toHour}`).toISOString();
  if (m.allDay ? m.toDay < m.fromDay : end < start) return { error: tr`La fine viene prima dell’inizio.` };
  // Any occurrence of a series can be opened: if the end comes before the real start the server says so.
  if (!before?.repeat && m.repeat && m.repeatUntil && m.repeatUntil < m.fromDay)
    return { error: tr`La ripetizione finisce prima di cominciare.` };
  const repeatChanged =
    !!before && (m.repeat !== before.repeat || (!!m.repeat && m.repeatUntil !== before.repeatUntil));
  const rule = m.repeat === 'custom' ? '' : m.repeat;
  // What wasn't touched isn't sent: other programs' notices and guests stay as they are.
  const others = {
    ...((!before || String(m.reminders) !== String(before.reminders)) && { reminders: m.reminders }),
    ...((before ? m.guests.trim() !== before.guests.trim() : !!m.guests.trim()) && {
      guests: m.guests.trim() ? [m.guests.trim()] : [],
      from: m.from,
    }),
  };
  return {
    event: {
      title: m.title.trim(),
      start,
      end,
      allDay: m.allDay,
      tz: ZONE,
      location: m.location.trim(),
      description: m.description.trim(),
      repeat: rule || null,
      repeatUntil: (rule && m.repeatUntil) || null,
      ...(repeatChanged && m.repeat !== 'custom' && { changeRepeat: true }),
      ...others,
    },
  };
}
/** The form with what a message says; without a day, today and the next hour. */
export function suggestedForm(
  p: EventProposal,
  calendarId: string,
  now = new Date(),
  usualAlerts: UsualAlerts = USUAL_ALERTS,
): EventForm {
  const created = newForm(dayOf(now), calendarId, now, undefined, usualAlerts);
  const base = { ...created, title: p.title, location: p.location, description: p.description };
  if (!p.start) return base;
  if (p.allDay) {
    const [fromDay, toDay] = eventDays(p);
    return { ...base, allDay: true, fromDay, toDay, reminders: usualAlerts.allDay };
  }
  const [from, a] = [new Date(p.start), new Date(p.end)];
  return { ...base, fromDay: dayOf(from), fromHour: localTime(from), toDay: dayOf(a), toHour: localTime(a) };
}
/** Moving the start moves the end too, so the duration stays. */
export function withStart(m: EventForm, fromDay: string, fromHour: string): EventForm {
  if (!fromDay || !fromHour || !m.fromDay || !m.toDay) return { ...m, fromDay, fromHour };
  const days = Math.round((dateOf(fromDay).getTime() - dateOf(m.fromDay).getTime()) / 86_400_000);
  if (m.allDay || !m.fromHour || !m.toHour) return { ...m, fromDay, fromHour, toDay: addDays(m.toDay, days) };
  const duration = new Date(`${m.toDay}T${m.toHour}`).getTime() - new Date(`${m.fromDay}T${m.fromHour}`).getTime();
  const end = new Date(new Date(`${fromDay}T${fromHour}`).getTime() + Math.max(0, duration));
  return { ...m, fromDay, fromHour, toDay: dayOf(end), toHour: localTime(end) };
}
