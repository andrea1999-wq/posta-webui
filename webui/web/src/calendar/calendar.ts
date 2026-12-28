import type { CalendarEvent, CalendarView, EventTarget } from '../../../shared/types';
import { LINGUA } from '../core/util';
import { ORA, tr } from '../core/language';

/** Calendar arithmetic, without DOM. Days are "YYYY-MM-DD" in the viewer's time zone. */
export const FUSO = Intl.DateTimeFormat().resolvedOptions().timeZone || 'Europe/Berlin';

export const due = (n: number) => String(n).padStart(2, '0');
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

export type Vista = 'mese' | 'settimana' | 'elenco';
export const GIORNI_ELENCO = 42;
export const giorniVista = (v: Vista, g: string): string[] => (v === 'mese' ? giorniMese(g) : v === 'settimana' ? giorniSettimana(g) : fila(g, GIORNI_ELENCO));
/** The view used last on this device. */
export const vistaDiPrima = (): Vista => (['mese', 'settimana', 'elenco'] as const).find((x) => x === localStorage.getItem('vistaCalendario')) ?? 'mese';
/** From when to when a view asks for events. */
export const periodo = (giorni: string[]): [string, string] => [dataDi(giorni[0]!).toISOString(), dataDi(piuGiorni(giorni.at(-1)!, 1)).toISOString()];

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
export type Tempi = Pick<CalendarEvent, 'start' | 'end' | 'allDay'>;
export function quando(e: Tempi): string {
  const [p, u] = giorniEvento(e);
  if (e.allDay) return p === u ? tr`Tutto il giorno` : `${nomeGiorno(p, { day: 'numeric', month: 'short' })} – ${nomeGiorno(u, { day: 'numeric', month: 'short' })}`;
  return p === u ? `${ora(e.start)} – ${ora(e.end)}` : `${nomeGiorno(p, { day: 'numeric', month: 'short' })} ${ora(e.start)} – ${nomeGiorno(u, { day: 'numeric', month: 'short' })} ${ora(e.end)}`;
}

export const bersaglio = (e: CalendarEvent): EventTarget => ({ calendarId: e.calendarId, href: e.href, etag: e.etag, recurrenceId: e.recurrenceId, occurrence: e.start });
export const chiaveEvento = (e: Pick<CalendarEvent, 'calendarId' | 'href' | 'start'>): string => `${e.calendarId}${e.href}${e.start}`;

export const scrivibili = (fonti: { calendars: CalendarView[] }[] | undefined): CalendarView[] => (fonti ?? []).flatMap((f) => f.calendars).filter((c) => c.writable);
const ULTIMO = 'ultimoCalendario';
/** Where a new event goes: the calendar used last, or the first one shown. */
export const calendarioSolito = (l: CalendarView[]): CalendarView | undefined => l.find((c) => c.id === localStorage.getItem(ULTIMO)) ?? l.find((c) => c.visible) ?? l[0];
export const ricordaCalendario = (id: string) => localStorage.setItem(ULTIMO, id);
