import type { CalendarEvent, CalendarView, EventTarget } from '../../../shared/types';
import { LANGUAGE } from '../core/util';
import { NOW, tr } from '../core/language';

/** Calendar arithmetic, without DOM. Days are "YYYY-MM-DD" in the viewer's time zone. */
export const ZONE = Intl.DateTimeFormat().resolvedOptions().timeZone || 'Europe/Berlin';

export const twoDigits = (n: number) => String(n).padStart(2, '0');
export const dayOf = (d: Date) => `${d.getFullYear()}-${twoDigits(d.getMonth() + 1)}-${twoDigits(d.getDate())}`;
/** Local midnight. With clock changes a day doesn't always last 24 hours: count days, not hours. */
export function dateOf(g: string): Date {
  const [to, m, d] = g.split('-').map(Number);
  return new Date(to!, m! - 1, d!);
}
export function addDays(g: string, n: number): string {
  const d = dateOf(g);
  d.setDate(d.getDate() + n);
  return dayOf(d);
}
export function addMonths(g: string, n: number): string {
  const d = dateOf(g);
  const first = new Date(d.getFullYear(), d.getMonth() + n, 1);
  const last = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate();
  return dayOf(new Date(first.getFullYear(), first.getMonth(), Math.min(d.getDate(), last)));
}
/** The week starts on Monday. */
export const monday = (g: string) => addDays(g, -((dateOf(g).getDay() + 6) % 7));
const daysFrom = (from: string, n: number) => Array.from({ length: n }, (_, i) => addDays(from, i));
export const weekDays = (g: string) => daysFrom(monday(g), 7);
/** The whole weeks covering the month. */
export function monthDays(g: string): string[] {
  const from = monday(`${g.slice(0, 8)}01`);
  const end = addDays(addMonths(`${g.slice(0, 8)}01`, 1), -1);
  let n = 28;
  while (addDays(from, n - 1) < end) n += 7;
  return daysFrom(from, n);
}

export type View = 'mese' | 'settimana' | 'elenco';
export const LIST_DAYS = 42;
export const viewDays = (v: View, g: string): string[] =>
  v === 'mese' ? monthDays(g) : v === 'settimana' ? weekDays(g) : daysFrom(g, LIST_DAYS);
/** The view used last on this device. */
export const previousView = (): View =>
  (['mese', 'settimana', 'elenco'] as const).find((x) => x === localStorage.getItem('vistaCalendario')) ?? 'mese';
/** From when to when a view asks for events. */
export const period = (days: string[]): [string, string] => [
  dateOf(days[0]!).toISOString(),
  dateOf(addDays(days.at(-1)!, 1)).toISOString(),
];

/** First and last day taken up by an event. */
export function eventDays(e: Pick<CalendarEvent, 'start' | 'end' | 'allDay'>): [string, string] {
  if (e.allDay) {
    const u = addDays(e.end.slice(0, 10), -1);
    const p = e.start.slice(0, 10);
    return [p, u < p ? p : u];
  }
  const p = new Date(e.start);
  // What ends at midnight doesn't take up the next day.
  const u = new Date(Math.max(p.getTime(), new Date(e.end).getTime() - 1));
  return [dayOf(p), dayOf(u)];
}
/** A day's events: all-day ones first, then by time. */
export function eventsOfDay(l: CalendarEvent[], g: string): CalendarEvent[] {
  return l
    .filter((e) => {
      const [p, u] = eventDays(e);
      return p <= g && g <= u;
    })
    .sort(
      (to, b) =>
        Number(b.allDay) - Number(to.allDay) || to.start.localeCompare(b.start) || to.title.localeCompare(b.title),
    );
}

export interface Place {
  event: CalendarEvent;
  /** Minutes since the start of the day. */
  from: number;
  to: number;
  column: number;
  columns: number;
}
/** A day's timed events, side by side when they overlap. */
export function places(l: CalendarEvent[], g: string): Place[] {
  // The time the clock shows, not the time elapsed: on clock-change days they'd differ.
  const minutes = (iso: string, outside: number) => {
    const d = new Date(iso);
    const ownDay = dayOf(d);
    return ownDay === g ? d.getHours() * 60 + d.getMinutes() : ownDay < g ? 0 : outside;
  };
  const all = eventsOfDay(l, g)
    .filter((e) => !e.allDay)
    .map((event) => {
      const from = minutes(event.start, 1440);
      return { event, from, to: Math.min(1440, Math.max(minutes(event.end, 1440), from + 20)), column: 0, columns: 1 };
    })
    .sort((x, y) => x.from - y.from || y.to - x.to);
  let group: Place[] = [];
  let end = 0;
  const close = () => {
    const n = Math.max(0, ...group.map((p) => p.column + 1));
    for (const p of group) p.columns = n;
    group = [];
  };
  for (const p of all) {
    if (p.from >= end) close();
    const takenColumns = new Set(group.filter((q) => q.to > p.from).map((q) => q.column));
    while (takenColumns.has(p.column)) p.column++;
    end = group.length ? Math.max(end, p.to) : p.to;
    group.push(p);
  }
  close();
  return all;
}

export const timeOf = (iso: string) => new Date(iso).toLocaleTimeString(LANGUAGE, NOW);
export const dayName = (
  g: string,
  o: Intl.DateTimeFormatOptions = { weekday: 'long', day: 'numeric', month: 'long' },
) => dateOf(g).toLocaleDateString(LANGUAGE, o);
export type Times = Pick<CalendarEvent, 'start' | 'end' | 'allDay'>;
export function when(e: Times): string {
  const [p, u] = eventDays(e);
  if (e.allDay)
    return p === u
      ? tr`Tutto il giorno`
      : `${dayName(p, { day: 'numeric', month: 'short' })} – ${dayName(u, { day: 'numeric', month: 'short' })}`;
  return p === u
    ? `${timeOf(e.start)} – ${timeOf(e.end)}`
    : `${dayName(p, { day: 'numeric', month: 'short' })} ${timeOf(e.start)} – ${dayName(u, { day: 'numeric', month: 'short' })} ${timeOf(e.end)}`;
}

export const targetEvent = (e: CalendarEvent): EventTarget => ({
  calendarId: e.calendarId,
  href: e.href,
  etag: e.etag,
  recurrenceId: e.recurrenceId,
  occurrence: e.start,
});
export const eventKey = (e: Pick<CalendarEvent, 'calendarId' | 'href' | 'start'>): string =>
  `${e.calendarId}${e.href}${e.start}`;

export const writable = (sources: { calendars: CalendarView[] }[] | undefined): CalendarView[] =>
  (sources ?? []).flatMap((f) => f.calendars).filter((c) => c.writable);
const LAST = 'ultimoCalendario';
/** Where a new event goes: the calendar used last, or the first one shown. */
export const usualCalendar = (l: CalendarView[]): CalendarView | undefined =>
  l.find((c) => c.id === localStorage.getItem(LAST)) ?? l.find((c) => c.visible) ?? l[0];
export const rememberCalendar = (id: string) => localStorage.setItem(LAST, id);
