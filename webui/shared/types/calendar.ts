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
  /** A repetition changed by hand: which one it was originally. */
  recurrenceId: string | null;
  organizer: string | null;
  attendees: string[];
  guests: Guest[];
  /** Minutes before the start; negative: after it (whole days count from midnight). */
  reminders: number[];
  /** Address of the online meeting. */
  join: string | null;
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
  /** Without it, the ones it has stay. */
  reminders?: number[];
  /** Addresses to invite; without it, the guests stay as they are. */
  guests?: string[];
  /** Mailbox the invitations leave from. */
  from?: string;
}

export interface EventTarget {
  calendarId: string;
  href: string;
  etag: string | null;
  recurrenceId: string | null;
  /** Start of the occurrence touched. */
  occurrence: string;
}

export type InviteAnswer = 'accepted' | 'declined' | 'tentative';

export interface Guest {
  address: string;
  name: string;
  state: InviteAnswer | 'waiting';
}

/** The appointments of an .ics received by mail. */
export interface Invite {
  /** Whether every calendar said if it already has them. */
  checked: boolean;
  events: (Pick<
    CalendarEvent,
    | 'uid'
    | 'title'
    | 'start'
    | 'end'
    | 'allDay'
    | 'location'
    | 'description'
    | 'recurring'
    | 'organizer'
    | 'guests'
    | 'join'
  > & {
    /** Whoever sent the invitation takes it back. */
    cancelled: boolean;
    /** Whoever sent it expects an answer. */
    asks: boolean;
    /** It's a guest's answer to one's own invitation. */
    reply: Guest | null;
    /** What was already answered. */
    answer: InviteAnswer | '';
    /** Where it already is; `same`: nothing has changed since then. */
    saved: { calendarId: string; calendar: string; start: string; end: string; allDay: boolean; same: boolean } | null;
  })[];
}

export interface InviteResult {
  added: number;
  updated: number;
  removed: number;
}

/** An event read in the text of a message; `start` empty: no day was found. */
export type EventProposal = Pick<CalendarEvent, 'title' | 'start' | 'end' | 'allDay' | 'location' | 'description'>;

export interface Place {
  /** Its name, or street and number. */
  title: string;
  /** Where it is. */
  detail: string;
  /** All of it on one line, as written in the event. */
  address: string;
}
export interface PlacesResponse {
  /** False: whoever runs the server turned the search off. */
  available: boolean;
  places: Place[];
}
