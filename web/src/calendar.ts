import type { CalendarEvent, EventInput, EventProposal, EventTarget, OauthProvider } from '../../shared/types';
import { formatAddress, LINGUA } from './util';
import { ORA, tr } from './language';
import { YAHOO } from './accountForm';

/** Calendar arithmetic, without DOM. Days are "YYYY-MM-DD" in the viewer's time zone. */
export const FUSO = Intl.DateTimeFormat().resolvedOptions().timeZone || 'Europe/Berlin';

const due = (n: number) => String(n).padStart(2, '0');
export const giornoDi = (d: Date) => `${d.getFullYear()}-${due(d.getMonth() + 1)}-${due(d.getDate())}`;
/** Local midnight. With clock changes a day doesn't always last 24 hours: count days, not hours. */
export function dataDi(g: string): Date {
  const [a, m, d] = g.split('-').map(Number);
  return new Date(a!, m! - 1, d!);
}
export function piuGiorni(g: string, n: number): string {
  const d = dataDi(g);
  d.setDate(d.getDate() + n);
  return giornoDi(d);
}
export function piuMesi(g: string, n: number): string {
  const d = dataDi(g);
  const primo = new Date(d.getFullYear(), d.getMonth() + n, 1);
  const ultimo = new Date(primo.getFullYear(), primo.getMonth() + 1, 0).getDate();
  return giornoDi(new Date(primo.getFullYear(), primo.getMonth(), Math.min(d.getDate(), ultimo)));
}
/** The week starts on Monday. */
export const lunedi = (g: string) => piuGiorni(g, -((dataDi(g).getDay() + 6) % 7));
const fila = (da: string, n: number) => Array.from({ length: n }, (_, i) => piuGiorni(da, i));
export const giorniSettimana = (g: string) => fila(lunedi(g), 7);
/** The whole weeks covering the month. */
export function giorniMese(g: string): string[] {
  const da = lunedi(`${g.slice(0, 8)}01`);
  const fine = piuGiorni(piuMesi(`${g.slice(0, 8)}01`, 1), -1);
  let n = 28;
  while (piuGiorni(da, n - 1) < fine) n += 7;
  return fila(da, n);
}

/** First and last day taken up by an event. */
export function giorniEvento(e: Pick<CalendarEvent, 'start' | 'end' | 'allDay'>): [string, string] {
  if (e.allDay) {
    const u = piuGiorni(e.end.slice(0, 10), -1);
    const p = e.start.slice(0, 10);
    return [p, u < p ? p : u];
  }
  const p = new Date(e.start);
  // What ends at midnight doesn't take up the next day.
  const u = new Date(Math.max(p.getTime(), new Date(e.end).getTime() - 1));
  return [giornoDi(p), giornoDi(u)];
}
/** A day's events: all-day ones first, then by time. */
export function eventiDelGiorno(l: CalendarEvent[], g: string): CalendarEvent[] {
  return l
    .filter((e) => {
      const [p, u] = giorniEvento(e);
      return p <= g && g <= u;
    })
    .sort((a, b) => Number(b.allDay) - Number(a.allDay) || a.start.localeCompare(b.start) || a.title.localeCompare(b.title));
}

export interface Posto {
  evento: CalendarEvent;
  /** Minutes since the start of the day. */
  da: number;
  a: number;
  colonna: number;
  colonne: number;
}
/** A day's timed events, side by side when they overlap. */
export function posti(l: CalendarEvent[], g: string): Posto[] {
  // The time the clock shows, not the time elapsed: on clock-change days they'd differ.
  const minuti = (iso: string, fuori: number) => {
    const d = new Date(iso);
    const suo = giornoDi(d);
    return suo === g ? d.getHours() * 60 + d.getMinutes() : suo < g ? 0 : fuori;
  };
  const tutti = eventiDelGiorno(l, g)
    .filter((e) => !e.allDay)
    .map((evento) => {
      const da = minuti(evento.start, 1440);
      return { evento, da, a: Math.min(1440, Math.max(minuti(evento.end, 1440), da + 20)), colonna: 0, colonne: 1 };
    })
    .sort((x, y) => x.da - y.da || y.a - x.a);
  let gruppo: Posto[] = [];
  let fine = 0;
  const chiudi = () => {
    const n = Math.max(0, ...gruppo.map((p) => p.colonna + 1));
    for (const p of gruppo) p.colonne = n;
    gruppo = [];
  };
  for (const p of tutti) {
    if (p.da >= fine) chiudi();
    const prese = new Set(gruppo.filter((q) => q.a > p.da).map((q) => q.colonna));
    while (prese.has(p.colonna)) p.colonna++;
    fine = gruppo.length ? Math.max(fine, p.a) : p.a;
    gruppo.push(p);
  }
  chiudi();
  return tutti;
}

export const ora = (iso: string) => new Date(iso).toLocaleTimeString(LINGUA, ORA);
export const nomeGiorno = (g: string, o: Intl.DateTimeFormatOptions = { weekday: 'long', day: 'numeric', month: 'long' }) => dataDi(g).toLocaleDateString(LINGUA, o);
export function quando(e: Pick<CalendarEvent, 'start' | 'end' | 'allDay'>): string {
  const [p, u] = giorniEvento(e);
  if (e.allDay) return p === u ? tr`Tutto il giorno` : `${nomeGiorno(p, { day: 'numeric', month: 'short' })} – ${nomeGiorno(u, { day: 'numeric', month: 'short' })}`;
  return p === u ? `${ora(e.start)} – ${ora(e.end)}` : `${nomeGiorno(p, { day: 'numeric', month: 'short' })} ${ora(e.start)} – ${nomeGiorno(u, { day: 'numeric', month: 'short' })} ${ora(e.end)}`;
}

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

/** Half an hour before, or as chosen last time. */
const PROMEMORIA_SUO = 'promemoria';
export function promemoriaSolito(): number[] {
  try {
    const l: unknown = JSON.parse(localStorage.getItem(PROMEMORIA_SUO) ?? '');
    if (Array.isArray(l)) return l.filter((n): n is number => Number.isInteger(n) && n >= 0 && n <= 40_320).slice(0, MAX_PROMEMORIA);
  } catch {
    /* never chosen */
  }
  return [30];
}
export const ricordaPromemoria = (m: Pick<Modulo, 'allDay' | 'reminders'>): void => {
  if (!m.allDay) localStorage.setItem(PROMEMORIA_SUO, JSON.stringify(m.reminders));
};

export function moduloNuovo(g: string, calendarId: string, adesso = new Date(), alle?: number): Modulo {
  // Today the next full hour is offered; on other days, nine o'clock.
  const h = alle ?? (g === giornoDi(adesso) ? Math.min(23, adesso.getHours() + 1) : 9);
  const fine = h === 23 ? { al: piuGiorni(g, 1), alleA: '00:00' } : { al: g, alleA: `${due(h + 1)}:00` };
  return { calendarId, title: '', allDay: false, dal: g, alleDa: `${due(h)}:00`, ...fine, location: '', description: '', repeat: '', repeatUntil: '', reminders: promemoriaSolito(), guests: '', from: '' };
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
export function moduloProposto(p: EventProposal, calendarId: string, adesso = new Date()): Modulo {
  const nuovo = moduloNuovo(giornoDi(adesso), calendarId, adesso);
  const base = { ...nuovo, title: p.title, location: p.location, description: p.description };
  if (!p.start) return base;
  if (p.allDay) {
    const [dal, al] = giorniEvento(p);
    return { ...base, allDay: true, dal, al, reminders: nuovo.reminders.length ? [900] : [] };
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

/** As many as the server keeps (calendar.rs). */
export const MAX_PROMEMORIA = 5;
/** Those that can be chosen. For whole days they're at nine in the morning. */
export const promemoriaOfferti = (allDay: boolean): number[] => (allDay ? [-540, 900, 2340, 9540] : [0, 5, 10, 15, 30, 60, 120, 1440, 2880, 10_080]);
export function nomePromemoria(n: number, allDay: boolean): string {
  if (allDay) {
    const mezzanotte = Math.ceil(n / 1440);
    const alle = `${due(Math.floor((mezzanotte * 1440 - n) / 60))}:${due((mezzanotte * 1440 - n) % 60)}`;
    if (mezzanotte <= 0) return tr`Il giorno stesso alle ${alle}`;
    return mezzanotte === 1 ? tr`Il giorno prima alle ${alle}` : tr`${mezzanotte} giorni prima alle ${alle}`;
  }
  if (n <= 0) return n === 0 ? tr`All'inizio` : tr`${-n} minuti dopo l'inizio`;
  if (n % 1440 === 0) return n === 1440 ? tr`Un giorno prima` : tr`${n / 1440} giorni prima`;
  if (n % 60 === 0) return n === 60 ? tr`Un'ora prima` : tr`${n / 60} ore prima`;
  return n === 1 ? tr`Un minuto prima` : tr`${n} minuti prima`;
}

/** Where a map shows this place; `null`: it isn't a place but a link. */
export function mappa(location: string, ios = false): string | null {
  const l = location.split('\n').map((r) => r.trim()).filter(Boolean).join(', ');
  if (!l || /https?:\/\//i.test(l)) return null;
  const q = encodeURIComponent(l.slice(0, 300));
  // On iPhone and iPad it's the address that opens Maps itself, not a page about it.
  return ios ? `https://maps.apple.com/?q=${q}` : `https://www.google.com/maps/search/?api=1&query=${q}`;
}

type Tempi = Pick<CalendarEvent, 'start' | 'end' | 'allDay'>;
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
export const chiaveEvento = (e: Pick<CalendarEvent, 'calendarId' | 'href' | 'start'>): string => `${e.calendarId}${e.href}${e.start}`;

export const bersaglio = (e: CalendarEvent): EventTarget => ({ calendarId: e.calendarId, href: e.href, etag: e.etag, recurrenceId: e.recurrenceId, occurrence: e.start });

/** Calendar services with the address ready. */
export interface ServizioCalendario {
  id: string;
  nome: string;
  kind: 'caldav' | 'ics';
  url?: string;
  domini?: string[];
  nota?: string;
  /** If the server has the sign-in on, you sign in on its site, without copying anything. */
  oauth?: OauthProvider;
}
export const SERVIZI: ServizioCalendario[] = [
  { id: 'icloud', nome: 'iCloud', kind: 'caldav', url: 'https://caldav.icloud.com/', domini: ['icloud.com', 'me.com', 'mac.com'], nota: tr`Serve una password specifica per le app, da creare su account.apple.com.` },
  { id: 'google', nome: 'Google', kind: 'ics', oauth: 'google', domini: ['gmail.com', 'googlemail.com'], nota: tr`Sola lettura. In Google Calendar, dal computer: Impostazioni del calendario, «Integra calendario», copia l’«Indirizzo segreto in formato iCal».` },
  { id: 'microsoft', nome: tr`Outlook e Microsoft 365`, kind: 'ics', domini: ['outlook.com', 'outlook.it', 'hotmail.com', 'hotmail.it', 'live.com', 'live.it', 'msn.com'], nota: tr`Sola lettura. In Outlook sul web: Impostazioni, Calendario, «Calendari condivisi», «Pubblica un calendario», copia il collegamento ICS. L’azienda può averlo disattivato.` },
  { id: 'yahoo', nome: 'Yahoo', kind: 'caldav', url: 'https://caldav.calendar.yahoo.com/', domini: YAHOO, nota: tr`Serve una password per le app.` },
  { id: 'infomaniak', nome: 'Infomaniak', kind: 'caldav', url: 'https://sync.infomaniak.com/', domini: ['ik.me', 'ikmail.com', 'etik.com'], nota: tr`Il nome utente e la password per le app sono nella pagina «Sincronizza» del calendario Infomaniak.` },
  { id: 'nextcloud', nome: 'Nextcloud', kind: 'caldav', nota: tr`Scrivi l’indirizzo del tuo Nextcloud; serve una password per le app, da Impostazioni, Sicurezza.` },
  { id: 'fastmail', nome: 'Fastmail', kind: 'caldav', url: 'https://caldav.fastmail.com/dav/calendars', domini: ['fastmail.com', 'fastmail.fm'], nota: tr`Serve una password per le app.` },
  { id: 'gmx', nome: 'GMX', kind: 'caldav', url: 'https://caldav.gmx.net/begenda/dav/users/', domini: ['gmx.de', 'gmx.net', 'gmx.at', 'gmx.ch'] },
  { id: 'webde', nome: 'WEB.DE', kind: 'caldav', url: 'https://caldav.web.de/begenda/dav/users/', domini: ['web.de'] },
  { id: 'posteo', nome: 'Posteo', kind: 'caldav', url: 'https://posteo.de:8443/', domini: ['posteo.de', 'posteo.net'] },
  { id: 'aruba', nome: 'Aruba', kind: 'caldav', url: 'https://syncdav.aruba.it/' },
  { id: 'aol', nome: 'AOL', kind: 'caldav', url: 'https://caldav.aol.com/', domini: ['aol.com'] },
  { id: 'caldav', nome: tr`Altro CalDAV`, kind: 'caldav' },
  { id: 'ics', nome: tr`Indirizzo iCal (.ics)`, kind: 'ics', nota: tr`Sola lettura: festività, turni, calendari pubblicati.` },
];
