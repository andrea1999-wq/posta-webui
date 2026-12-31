import type {
  AttachmentView,
  CalendarView,
  CalendarEvent,
  Guest,
  Invite,
  InviteResult,
  Preferences,
} from '../../../shared/types';
import { eventDays, dayName, timeOf, when } from './calendar';
import { tr } from '../core/language';

/** As on the server (format/received.rs). */
export const isIcs = (a: Pick<AttachmentView, 'filename' | 'mimeType'>) =>
  ['text/calendar', 'application/ics'].includes(a.mimeType) || a.filename.toLowerCase().endsWith('.ics');

type Moment = Pick<CalendarEvent, 'start' | 'end' | 'allDay'>;
/** "giovedì 2 luglio 2026 · 11:00 – 11:30" */
export function whenInvite(e: Moment): string {
  const [p, u] = eventDays(e);
  if (p !== u) return when(e);
  return `${dayName(p, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })} · ${!e.allDay && e.start === e.end ? timeOf(e.start) : when(e)}`;
}

/** What is left to do with the appointments of a file. */
export function toDo(i: Invite): 'add' | 'update' | 'remove' | 'reply' | null {
  // Someone's answer: it's written next to their name, if it's one of our events.
  if (i.events.some((e) => e.reply)) return i.events.some((e) => e.reply && e.saved && !e.saved.same) ? 'reply' : null;
  if (i.events.some((e) => !e.cancelled && !e.saved)) return 'add';
  if (i.events.some((e) => !e.cancelled && e.saved && !e.saved.same)) return 'update';
  return i.events.some((e) => e.cancelled && e.saved) ? 'remove' : null;
}

/** Where the settings say to put them; `null`: ask, also when the calendar chosen is no longer there. */
export const destination = (
  prefs: Pick<Preferences, 'inviteTarget'> | undefined,
  calendars: CalendarView[],
): string | null => {
  const t = prefs?.inviteTarget;
  return t && (t === 'app' || calendars.some((c) => c.id === t)) ? t : null;
};

export function outcome(r: InviteResult): string {
  if (r.added) return tr`Aggiunto al calendario`;
  if (r.updated) return tr`Aggiornato nel calendario`;
  return r.removed ? tr`Tolto dal calendario` : tr`Nel calendario non c'era: niente da fare`;
}

/** "Bruno ci sarà" */
export function hasAnswered(r: Guest): string {
  const who = r.name || r.address;
  return r.state === 'accepted'
    ? tr`${who} ci sarà`
    : r.state === 'declined'
      ? tr`${who} non ci sarà`
      : tr`${who} forse ci sarà`;
}
