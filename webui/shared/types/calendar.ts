export interface CalendarView {
  id: string;
  name: string;
  color: string;
  visible: boolean;
  writable: boolean;
}

/** A connected calendar service. Password and full address never go back to the browser. */
export interface CalendarSource {
  id: string;
  kind: 'caldav' | 'ics' | 'google';
  name: string;
  host: string;
  user: string;
  calendars: CalendarView[];
}

export interface CalendarSourceInput {
  kind: 'caldav' | 'ics';
  name: string;
  url: string;
  user: string;
  password: string;
}

/** A calendar entry; repeating ones already arrive one at a time. */
export interface CalendarEvent {
  calendarId: string;
  href: string;
  etag: string | null;
  editable: boolean;
  uid: string;
  title: string;
  /** ISO time, or just the date if it lasts all day (`end` is the day after the last). */
  start: string;
  end: string;
  allDay: boolean;
  location: string;
  description: string;
  tentative: boolean;
  recurring: boolean;
  /** How often; `custom` if it's a rule that can't be chosen here. */
  repeat: EventRepeat | 'custom' | null;
  repeatUntil: string | null;
  /** Ripetizione cambiata a mano: quale era in origine. */
  recurrenceId: string | null;
  organizer: string | null;
  attendees: string[];
}

export interface EventsResponse {
  events: CalendarEvent[];
  errors: { calendarId: string; name: string; error: string }[];
  /** What the server already had ready: the current ones are to be asked for. */
  stale?: boolean;
}

export type EventRepeat = 'daily' | 'weekly' | 'monthly' | 'yearly';

export interface EventInput {
  title: string;
  start: string;
  end: string;
  allDay: boolean;
  tz: string;
  location: string;
  description: string;
  repeat?: EventRepeat | null;
  /** Last day of the repetition. */
  repeatUntil?: string | null;
  /** On an existing event: the repetition written here applies. Without it, it keeps the one it has. */
  changeRepeat?: boolean;
}

export interface EventTarget {
  calendarId: string;
  href: string;
  etag: string | null;
  recurrenceId: string | null;
  /** Start of the occurrence touched. */
  occurrence: string;
}
