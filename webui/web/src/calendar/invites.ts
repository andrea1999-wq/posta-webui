import type { AttachmentView, CalendarView, CalendarEvent, Guest, Invite, InviteResult, Preferences } from '../../../shared/types';
import { giorniEvento, nomeGiorno, ora, quando } from './calendar';
import { tr } from '../core/language';

/** As on the server (format/received.rs). */
export const isIcs = (a: Pick<AttachmentView, 'filename' | 'mimeType'>) => ['text/calendar', 'application/ics'].includes(a.mimeType) || a.filename.toLowerCase().endsWith('.ics');

type Momento = Pick<CalendarEvent, 'start' | 'end' | 'allDay'>;
/** "giovedì 2 luglio 2026 · 11:00 – 11:30" */
export function quandoInvito(e: Momento): string {
  const [p, u] = giorniEvento(e);
  if (p !== u) return quando(e);
  return `${nomeGiorno(p, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })} · ${!e.allDay && e.start === e.end ? ora(e.start) : quando(e)}`;
}

/** What is left to do with the appointments of a file. */
export function daFare(i: Invite): 'add' | 'update' | 'remove' | 'reply' | null {
  // Someone's answer: it's written next to their name, if it's one of our events.
  if (i.events.some((e) => e.reply)) return i.events.some((e) => e.reply && e.saved && !e.saved.same) ? 'reply' : null;
  if (i.events.some((e) => !e.cancelled && !e.saved)) return 'add';
  if (i.events.some((e) => !e.cancelled && e.saved && !e.saved.same)) return 'update';
  return i.events.some((e) => e.cancelled && e.saved) ? 'remove' : null;
}

/** Where the settings say to put them; `null`: ask, also when the calendar chosen is no longer there. */
export const destinazione = (prefs: Pick<Preferences, 'inviteTarget'> | undefined, calendari: CalendarView[]): string | null => {
  const t = prefs?.inviteTarget;
  return t && (t === 'app' || calendari.some((c) => c.id === t)) ? t : null;
};

export function esito(r: InviteResult): string {
  if (r.added) return tr`Aggiunto al calendario`;
  if (r.updated) return tr`Aggiornato nel calendario`;
  return r.removed ? tr`Tolto dal calendario` : tr`Nel calendario non c'era: niente da fare`;
}

/** "Bruno ci sarà" */
export function haRisposto(r: Guest): string {
  const chi = r.name || r.address;
  return r.state === 'accepted' ? tr`${chi} ci sarà` : r.state === 'declined' ? tr`${chi} non ci sarà` : tr`${chi} forse ci sarà`;
}
