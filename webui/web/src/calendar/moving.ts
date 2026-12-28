import type { CalendarEvent, EventInput } from '../../../shared/types';
import { FUSO, piuGiorni, type Tempi } from './calendar';

/** Moving and stretching an event with the pointer: only the arithmetic, the gestures are in `drag.ts`. */
/** The same event some days and minutes later. By the clock on the wall: the time stays also across clock changes. */
export function spostato(e: Tempi, giorni: number, minuti = 0): Pick<CalendarEvent, 'start' | 'end'> {
  if (e.allDay) return { start: piuGiorni(e.start.slice(0, 10), giorni), end: piuGiorni(e.end.slice(0, 10), giorni) };
  const da = new Date(e.start);
  const nuovo = new Date(da.getFullYear(), da.getMonth(), da.getDate() + giorni, da.getHours(), da.getMinutes() + minuti);
  return { start: nuovo.toISOString(), end: new Date(nuovo.getTime() + new Date(e.end).getTime() - da.getTime()).toISOString() };
}
/** The same event, longer or shorter: at least a quarter of an hour. */
export const allungato = (e: Tempi, minuti: number): Pick<CalendarEvent, 'start' | 'end'> => ({ start: e.start, end: new Date(Math.max(new Date(e.start).getTime() + 900_000, new Date(e.end).getTime() + minuti * 60_000)).toISOString() });
/** What to send for an event moved with the mouse: all the rest stays as it is. */
export const daSpostare = (e: CalendarEvent, t: Pick<CalendarEvent, 'start' | 'end'>): EventInput => ({ title: e.title, ...t, allDay: e.allDay, tz: FUSO, location: e.location, description: e.description });
