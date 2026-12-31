import type { CalendarEvent, EventInput } from '../../../shared/types';
import { ZONE, addDays, type Times } from './calendar';

/** Moving and stretching an event with the pointer: only the arithmetic, the gestures are in `drag.ts`. */
/** The same event some days and minutes later. By the clock on the wall: the time stays also across clock changes. */
export function relocated(e: Times, days: number, minutes = 0): Pick<CalendarEvent, 'start' | 'end'> {
  if (e.allDay) return { start: addDays(e.start.slice(0, 10), days), end: addDays(e.end.slice(0, 10), days) };
  const from = new Date(e.start);
  const created = new Date(
    from.getFullYear(),
    from.getMonth(),
    from.getDate() + days,
    from.getHours(),
    from.getMinutes() + minutes,
  );
  return {
    start: created.toISOString(),
    end: new Date(created.getTime() + new Date(e.end).getTime() - from.getTime()).toISOString(),
  };
}
/** The same event, longer or shorter: at least a quarter of an hour. */
export const lengthened = (e: Times, minutes: number): Pick<CalendarEvent, 'start' | 'end'> => ({
  start: e.start,
  end: new Date(
    Math.max(new Date(e.start).getTime() + 900_000, new Date(e.end).getTime() + minutes * 60_000),
  ).toISOString(),
});
/** What to send for an event moved with the mouse: all the rest stays as it is. */
export const toMove = (e: CalendarEvent, t: Pick<CalendarEvent, 'start' | 'end'>): EventInput => ({
  title: e.title,
  ...t,
  allDay: e.allDay,
  tz: ZONE,
  location: e.location,
  description: e.description,
});
