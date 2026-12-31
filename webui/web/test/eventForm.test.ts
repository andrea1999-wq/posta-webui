import { describe, expect, it } from 'vitest';
import { withStart, fromForm, formOf, newForm, suggestedForm } from '../src/calendar/eventForm';
import { lengthened, toMove, relocated } from '../src/calendar/moving';
import { toSearch, mapLink } from '../src/calendar/places';
import { reminderName, offeredReminders } from '../src/calendar/reminders';
import { ev, l } from './event';

describe('un evento, dai campi al server', () => {
  it('dal modulo al server e ritorno, con l’ultimo giorno compreso', () => {
    const holiday = ev('Ferie', '2026-08-10', '2026-08-15');
    expect(formOf(holiday)).toMatchObject({ fromDay: '2026-08-10', toDay: '2026-08-14' });
    expect(fromForm(formOf(holiday))).toMatchObject({
      event: { start: '2026-08-10', end: '2026-08-15', allDay: true },
    });
    const now = ev('Cena', l('2026-08-10T20:00'), l('2026-08-11T01:00'));
    expect(fromForm(formOf(now))).toMatchObject({ event: { start: now.start, end: now.end } });
    const n = newForm('2026-08-10', 'c', new Date('2026-08-10T23:30'));
    expect(n).toMatchObject({ fromHour: '23:00', toDay: '2026-08-11', toHour: '00:00' });
    expect(fromForm(n)).toEqual({ error: 'Dai un titolo all’evento.' });
    expect(fromForm({ ...n, title: 'x', toDay: '2026-08-09' })).toHaveProperty('error');
    expect(fromForm({ ...n, title: 'x', repeat: 'weekly', repeatUntil: '2026-08-01' })).toHaveProperty('error');
    // The repetition is only sent if it changed; the end may come before the opened occurrence.
    const series = formOf({ ...now, recurring: true, repeat: 'weekly', repeatUntil: null });
    expect(fromForm({ ...series, title: 'y' }, series)).not.toHaveProperty('event.changeRepeat');
    expect(fromForm({ ...series, repeatUntil: '2026-01-01' }, series)).toMatchObject({
      event: { repeat: 'weekly', repeatUntil: '2026-01-01', changeRepeat: true },
    });
    expect(fromForm({ ...series, repeat: '' }, series)).toMatchObject({
      event: { repeat: null, changeRepeat: true },
    });
    const custom = formOf({ ...now, recurring: true, repeat: 'custom' });
    expect(fromForm(custom, custom)).toMatchObject({ event: { repeat: null } });
    expect(fromForm(custom, custom)).not.toHaveProperty('event.changeRepeat');
  });
  it('spostando l’inizio la durata resta', () => {
    const m = formOf(ev('Cena', l('2026-08-10T20:00'), l('2026-08-10T22:30')));
    expect(withStart(m, '2026-08-12', '23:00')).toMatchObject({
      fromDay: '2026-08-12',
      toDay: '2026-08-13',
      toHour: '01:30',
    });
    expect(withStart({ ...m, allDay: true, toDay: '2026-08-11' }, '2026-08-12', '20:00')).toMatchObject({
      toDay: '2026-08-13',
    });
  });
  it('manda promemoria e invitati solo se sono cambiati', () => {
    const e = {
      ...ev('Cena', l('2026-08-10T20:00'), l('2026-08-10T22:00')),
      reminders: [10],
      guests: [{ address: 'a@example.com', name: 'Rossi, Anna', state: 'accepted' as const }],
    };
    const m = formOf(e);
    expect(m.guests).toBe('"Rossi, Anna" <a@example.com>');
    expect(fromForm({ ...m, title: 'x' }, m)).not.toHaveProperty('event.reminders');
    expect(fromForm({ ...m, title: 'x' }, m)).not.toHaveProperty('event.guests');
    expect(fromForm({ ...m, reminders: [], guests: '' }, m)).toMatchObject({ event: { reminders: [], guests: [] } });
    const n = { ...newForm('2026-08-10', 'c'), title: 'x' };
    expect(n.reminders).toEqual([30]);
    expect(fromForm(n)).toMatchObject({ event: { reminders: [30] } });
    expect(fromForm(n)).not.toHaveProperty('event.guests');
    expect(fromForm({ ...n, guests: 'a@example.com, ', from: 'casella' })).toMatchObject({
      event: { guests: ['a@example.com,'], from: 'casella' },
    });
  });
  it('chiama i promemoria con il loro nome', () => {
    expect(offeredReminders(false).map((n) => reminderName(n, false))).toEqual([
      "All'inizio",
      '5 minuti prima',
      '10 minuti prima',
      '15 minuti prima',
      '30 minuti prima',
      "Un'ora prima",
      '2 ore prima',
      'Un giorno prima',
      '2 giorni prima',
      '7 giorni prima',
    ]);
    expect(offeredReminders(true).map((n) => reminderName(n, true))).toEqual([
      'Il giorno stesso alle 09:00',
      'Il giorno prima alle 09:00',
      '2 giorni prima alle 09:00',
      '7 giorni prima alle 09:00',
    ]);
    expect([reminderName(0, true), reminderName(90, false), reminderName(-5, false)]).toEqual([
      'Il giorno stesso alle 00:00',
      '90 minuti prima',
      "5 minuti dopo l'inizio",
    ]);
  });
  it('sposta con l’orologio al muro, anche quando cambia l’ora', () => {
    const e = ev('x', l('2026-10-24T09:00'), l('2026-10-24T10:30'));
    expect(relocated(e, 1)).toEqual({ start: l('2026-10-25T09:00'), end: l('2026-10-25T10:30') });
    expect(relocated(e, 0, -45)).toEqual({ start: l('2026-10-24T08:15'), end: l('2026-10-24T09:45') });
    expect(relocated(ev('f', '2026-10-24', '2026-10-26'), 2)).toEqual({ start: '2026-10-26', end: '2026-10-28' });
    expect(lengthened(e, 30)).toEqual({ start: e.start, end: l('2026-10-24T11:00') });
    expect(lengthened(e, -600)).toEqual({ start: e.start, end: l('2026-10-24T09:15') });
    expect(toMove(e, relocated(e, 1))).not.toHaveProperty('changeRepeat');
  });
  it('dal messaggio al modulo, e sulla mappa solo i luoghi', () => {
    const p = {
      title: 'Visita',
      start: l('2026-06-11T09:30'),
      end: l('2026-06-11T10:30'),
      allDay: false,
      location: 'Via Roma 1',
      description: 'd',
    };
    expect(suggestedForm(p, 'c')).toMatchObject({
      title: 'Visita',
      fromDay: '2026-06-11',
      fromHour: '09:30',
      toHour: '10:30',
      location: 'Via Roma 1',
      calendarId: 'c',
    });
    expect(suggestedForm({ ...p, start: '2026-06-11', end: '2026-06-12', allDay: true }, 'c')).toMatchObject({
      allDay: true,
      fromDay: '2026-06-11',
      toDay: '2026-06-11',
      reminders: [900],
    });
    expect(suggestedForm({ ...p, start: '', end: '' }, 'c', new Date('2026-06-01T10:20'))).toMatchObject({
      fromDay: '2026-06-01',
      fromHour: '11:00',
    });
    expect(mapLink('Via Roma 1\nMilano')).toBe(
      'https://www.google.com/maps/search/?api=1&query=Via%20Roma%201%2C%20Milano',
    );
    expect([mapLink(''), mapLink('https://meet.google.com/abc')]).toEqual([null, null]);
  });
  it('i promemoria di serie sono quelli scelti nelle impostazioni', () => {
    const usualAlerts = { timed: [5, 60], allDay: [] };
    expect(newForm('2026-08-10', 'c', new Date(), undefined, usualAlerts).reminders).toEqual([5, 60]);
    expect(
      suggestedForm(
        { title: 'x', start: '2026-06-11', end: '2026-06-12', allDay: true, location: '', description: '' },
        'c',
        new Date(),
        usualAlerts,
      ).reminders,
    ).toEqual([]);
  });
  it('cerca un posto solo quando c’è qualcosa da cercare', () => {
    expect(['', 'ab', '  a ', 'Via Roma', 'https://meet.google.com/abc'].map(toSearch)).toEqual([
      false,
      false,
      false,
      true,
      false,
    ]);
  });
});
