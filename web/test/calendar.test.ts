import { describe, expect, it } from 'vitest';
import type { CalendarEvent } from '../../shared/types';
import { FORNITORI } from '../src/accountForm';
import { allungato, conInizio, daModulo, daSpostare, eventiDelGiorno, giorniEvento, giorniMese, giorniSettimana, lunedi, mappa, moduloDi, moduloNuovo, moduloProposto, nomePromemoria, piuGiorni, piuMesi, posti, promemoriaOfferti, SERVIZI, spostato } from '../src/calendar';

const ev = (title: string, start: string, end: string): CalendarEvent => ({
  calendarId: 'c', href: `/${title}`, etag: null, editable: true, uid: title, title, start, end, allDay: start.length === 10, location: '', description: '', tentative: false, recurring: false, repeat: null, repeatUntil: null, recurrenceId: null, organizer: null, attendees: [], guests: [], reminders: [], join: null,
});
/** A local time, whatever the time zone of whoever runs the tests. */
const l = (s: string) => new Date(s).toISOString();

describe('calendario', () => {
  it('mostra il mese a settimane intere, da lunedì', () => {
    const g = giorniMese('2026-12-22');
    expect([g[0], g.at(-1), g.length]).toEqual(['2026-11-30', '2027-01-03', 35]);
    expect(giorniMese('2027-02-10')).toHaveLength(28); // starts on Monday
    expect(giorniMese('2026-08-01')).toHaveLength(42);
    expect(lunedi('2026-12-27')).toBe('2026-12-21');
    expect(giorniSettimana('2026-12-21')[6]).toBe('2026-12-27');
  });
  it('conta i giorni, non le ore: regge il cambio dell’ora e i mesi corti', () => {
    expect(piuGiorni('2026-03-28', 2)).toBe('2026-03-30');
    expect(piuGiorni('2026-10-24', 2)).toBe('2026-10-26');
    expect([piuMesi('2026-01-31', 1), piuMesi('2026-12-31', -1), piuMesi('2026-12-05', 1)]).toEqual(['2026-02-28', '2026-11-30', '2027-01-05']);
  });
  it('sa quali giorni occupa un evento', () => {
    expect(giorniEvento(ev('a', '2026-06-03', '2026-06-05'))).toEqual(['2026-06-03', '2026-06-04']);
    expect(giorniEvento(ev('strano', '2026-06-03', '2026-06-03'))).toEqual(['2026-06-03', '2026-06-03']);
    expect(giorniEvento(ev('fino a mezzanotte', l('2026-06-03T22:00'), l('2026-06-04T00:00')))).toEqual(['2026-06-03', '2026-06-03']);
    const tutti = [ev('sera', l('2026-06-03T20:00'), l('2026-06-04T02:00')), ev('festa', '2026-06-03', '2026-06-04'), ev('alba', l('2026-06-03T06:00'), l('2026-06-03T07:00'))];
    expect(eventiDelGiorno(tutti, '2026-06-03').map((e) => e.title)).toEqual(['festa', 'alba', 'sera']);
    expect(eventiDelGiorno(tutti, '2026-06-04').map((e) => e.title)).toEqual(['sera']);
  });
  it('affianca quelli che si accavallano e solo quelli', () => {
    const g = '2026-06-03';
    const p = posti([ev('a', l(`${g}T09:00`), l(`${g}T11:00`)), ev('b', l(`${g}T10:00`), l(`${g}T12:00`)), ev('c', l(`${g}T11:00`), l(`${g}T11:30`)), ev('d', l(`${g}T15:00`), l(`${g}T15:00`)), ev('notte', l(`${g}T23:00`), l('2026-06-04T03:00'))], g);
    expect(p.map((x) => [x.evento.title, x.da, x.a, x.colonna, x.colonne])).toEqual([['a', 540, 660, 0, 2], ['b', 600, 720, 1, 2], ['c', 660, 690, 0, 2], ['d', 900, 920, 0, 1], ['notte', 1380, 1440, 0, 1]]);
    expect(posti([ev('notte', l(`${g}T23:00`), l('2026-06-04T03:00'))], '2026-06-04')[0]).toMatchObject({ da: 0, a: 180 });
  });
  it('dal modulo al server e ritorno, con l’ultimo giorno compreso', () => {
    const festa = ev('Ferie', '2026-08-10', '2026-08-15');
    expect(moduloDi(festa)).toMatchObject({ dal: '2026-08-10', al: '2026-08-14' });
    expect(daModulo(moduloDi(festa))).toMatchObject({ evento: { start: '2026-08-10', end: '2026-08-15', allDay: true } });
    const ora = ev('Cena', l('2026-08-10T20:00'), l('2026-08-11T01:00'));
    expect(daModulo(moduloDi(ora))).toMatchObject({ evento: { start: ora.start, end: ora.end } });
    const n = moduloNuovo('2026-08-10', 'c', new Date('2026-08-10T23:30'));
    expect(n).toMatchObject({ alleDa: '23:00', al: '2026-08-11', alleA: '00:00' });
    expect(daModulo(n)).toEqual({ errore: 'Dai un titolo all’evento.' });
    expect(daModulo({ ...n, title: 'x', al: '2026-08-09' })).toHaveProperty('errore');
    expect(daModulo({ ...n, title: 'x', repeat: 'weekly', repeatUntil: '2026-08-01' })).toHaveProperty('errore');
    // The repetition is only sent if it changed; the end may come before the opened occurrence.
    const serie = moduloDi({ ...ora, recurring: true, repeat: 'weekly', repeatUntil: null });
    expect(daModulo({ ...serie, title: 'y' }, serie)).not.toHaveProperty('evento.changeRepeat');
    expect(daModulo({ ...serie, repeatUntil: '2026-01-01' }, serie)).toMatchObject({ evento: { repeat: 'weekly', repeatUntil: '2026-01-01', changeRepeat: true } });
    expect(daModulo({ ...serie, repeat: '' }, serie)).toMatchObject({ evento: { repeat: null, changeRepeat: true } });
    const sua = moduloDi({ ...ora, recurring: true, repeat: 'custom' });
    expect(daModulo(sua, sua)).toMatchObject({ evento: { repeat: null } });
    expect(daModulo(sua, sua)).not.toHaveProperty('evento.changeRepeat');
  });
  it('spostando l’inizio la durata resta', () => {
    const m = moduloDi(ev('Cena', l('2026-08-10T20:00'), l('2026-08-10T22:30')));
    expect(conInizio(m, '2026-08-12', '23:00')).toMatchObject({ dal: '2026-08-12', al: '2026-08-13', alleA: '01:30' });
    expect(conInizio({ ...m, allDay: true, al: '2026-08-11' }, '2026-08-12', '20:00')).toMatchObject({ al: '2026-08-13' });
  });
  it('manda promemoria e invitati solo se sono cambiati', () => {
    const e = { ...ev('Cena', l('2026-08-10T20:00'), l('2026-08-10T22:00')), reminders: [10], guests: [{ address: 'a@example.com', name: 'Rossi, Anna', state: 'accepted' as const }] };
    const m = moduloDi(e);
    expect(m.guests).toBe('"Rossi, Anna" <a@example.com>');
    expect(daModulo({ ...m, title: 'x' }, m)).not.toHaveProperty('evento.reminders');
    expect(daModulo({ ...m, title: 'x' }, m)).not.toHaveProperty('evento.guests');
    expect(daModulo({ ...m, reminders: [], guests: '' }, m)).toMatchObject({ evento: { reminders: [], guests: [] } });
    const n = { ...moduloNuovo('2026-08-10', 'c'), title: 'x' };
    expect(n.reminders).toEqual([30]);
    expect(daModulo(n)).toMatchObject({ evento: { reminders: [30] } });
    expect(daModulo(n)).not.toHaveProperty('evento.guests');
    expect(daModulo({ ...n, guests: 'a@example.com, ', from: 'casella' })).toMatchObject({ evento: { guests: ['a@example.com,'], from: 'casella' } });
  });
  it('chiama i promemoria con il loro nome', () => {
    expect(promemoriaOfferti(false).map((n) => nomePromemoria(n, false))).toEqual(["All'inizio", '5 minuti prima', '10 minuti prima', '15 minuti prima', '30 minuti prima', "Un'ora prima", '2 ore prima', 'Un giorno prima', '2 giorni prima', '7 giorni prima']);
    expect(promemoriaOfferti(true).map((n) => nomePromemoria(n, true))).toEqual(['Il giorno stesso alle 09:00', 'Il giorno prima alle 09:00', '2 giorni prima alle 09:00', '7 giorni prima alle 09:00']);
    expect([nomePromemoria(0, true), nomePromemoria(90, false), nomePromemoria(-5, false)]).toEqual(['Il giorno stesso alle 00:00', '90 minuti prima', "5 minuti dopo l'inizio"]);
  });
  it('sposta con l’orologio al muro, anche quando cambia l’ora', () => {
    const e = ev('x', l('2026-10-24T09:00'), l('2026-10-24T10:30'));
    expect(spostato(e, 1)).toEqual({ start: l('2026-10-25T09:00'), end: l('2026-10-25T10:30') });
    expect(spostato(e, 0, -45)).toEqual({ start: l('2026-10-24T08:15'), end: l('2026-10-24T09:45') });
    expect(spostato(ev('f', '2026-10-24', '2026-10-26'), 2)).toEqual({ start: '2026-10-26', end: '2026-10-28' });
    expect(allungato(e, 30)).toEqual({ start: e.start, end: l('2026-10-24T11:00') });
    expect(allungato(e, -600)).toEqual({ start: e.start, end: l('2026-10-24T09:15') });
    expect(daSpostare(e, spostato(e, 1))).not.toHaveProperty('changeRepeat');
  });
  it('dal messaggio al modulo, e sulla mappa solo i luoghi', () => {
    const p = { title: 'Visita', start: l('2026-06-11T09:30'), end: l('2026-06-11T10:30'), allDay: false, location: 'Via Roma 1', description: 'd' };
    expect(moduloProposto(p, 'c')).toMatchObject({ title: 'Visita', dal: '2026-06-11', alleDa: '09:30', alleA: '10:30', location: 'Via Roma 1', calendarId: 'c' });
    expect(moduloProposto({ ...p, start: '2026-06-11', end: '2026-06-12', allDay: true }, 'c')).toMatchObject({ allDay: true, dal: '2026-06-11', al: '2026-06-11', reminders: [900] });
    expect(moduloProposto({ ...p, start: '', end: '' }, 'c', new Date('2026-06-01T10:20'))).toMatchObject({ dal: '2026-06-01', alleDa: '11:00' });
    expect(mappa('Via Roma 1\nMilano')).toBe('https://www.google.com/maps/search/?api=1&query=Via%20Roma%201%2C%20Milano');
    expect(mappa('Via Roma 1', true)).toBe('https://maps.apple.com/?q=Via%20Roma%201');
    expect([mappa(''), mappa('https://meet.google.com/abc')]).toEqual([null, null]);
  });
  it('gli indirizzi pronti sono tutti cifrati', () => {
    for (const s of SERVIZI) if (s.url) expect(s.url).toMatch(/^https:\/\//);
    expect(new Set(SERVIZI.map((s) => s.id)).size).toBe(SERVIZI.length);
    // With a Yahoo mailbox the calendar offers the same address.
    const y = SERVIZI.find((s) => s.id === 'yahoo');
    expect([y?.kind, y?.url, y?.domini]).toEqual(['caldav', 'https://caldav.calendar.yahoo.com/', FORNITORI.find((f) => f.id === 'yahoo')!.domini]);
  });
});
