import type { CalendarEvent } from '../../shared/types';

/** An event for the tests. */
export const ev = (title: string, start: string, end: string): CalendarEvent => ({
  calendarId: 'c',
  href: `/${title}`,
  etag: null,
  editable: true,
  uid: title,
  title,
  start,
  end,
  allDay: start.length === 10,
  location: '',
  description: '',
  tentative: false,
  recurring: false,
  repeat: null,
  repeatUntil: null,
  recurrenceId: null,
  organizer: null,
  guests: [],
  reminders: [],
  join: null,
  attendees: [],
});
/** A local time, whatever the time zone of whoever runs the tests. */
export const l = (s: string) => new Date(s).toISOString();
