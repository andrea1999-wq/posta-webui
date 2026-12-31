import { describe, expect, it } from 'vitest';
import { PROVIDERS } from '../src/mailboxes/accountForm';
import {
  eventsOfDay,
  eventDays,
  monthDays,
  weekDays,
  monday,
  addDays,
  addMonths,
  places,
  dateOf,
  viewDays,
  LIST_DAYS,
  period,
} from '../src/calendar/calendar';
import { SERVICES } from '../src/calendar/services';
import { ev, l } from './event';

describe('calendario', () => {
  it('mostra il mese a settimane intere, da lunedì', () => {
    const g = monthDays('2026-12-22');
    expect([g[0], g.at(-1), g.length]).toEqual(['2026-11-30', '2027-01-03', 35]);
    expect(monthDays('2027-02-10')).toHaveLength(28); // starts on Monday
    expect(monthDays('2026-08-01')).toHaveLength(42);
    expect(monday('2026-12-27')).toBe('2026-12-21');
    expect(weekDays('2026-12-21')[6]).toBe('2026-12-27');
  });
  it('conta i giorni, non le ore: regge il cambio dell’ora e i mesi corti', () => {
    expect(addDays('2026-03-28', 2)).toBe('2026-03-30');
    expect(addDays('2026-10-24', 2)).toBe('2026-10-26');
    expect([addMonths('2026-01-31', 1), addMonths('2026-12-31', -1), addMonths('2026-12-05', 1)]).toEqual([
      '2026-02-28',
      '2026-11-30',
      '2027-01-05',
    ]);
  });
  it('sa quali giorni occupa un evento', () => {
    expect(eventDays(ev('a', '2026-06-03', '2026-06-05'))).toEqual(['2026-06-03', '2026-06-04']);
    expect(eventDays(ev('strano', '2026-06-03', '2026-06-03'))).toEqual(['2026-06-03', '2026-06-03']);
    expect(eventDays(ev('fino a mezzanotte', l('2026-06-03T22:00'), l('2026-06-04T00:00')))).toEqual([
      '2026-06-03',
      '2026-06-03',
    ]);
    const all = [
      ev('sera', l('2026-06-03T20:00'), l('2026-06-04T02:00')),
      ev('festa', '2026-06-03', '2026-06-04'),
      ev('alba', l('2026-06-03T06:00'), l('2026-06-03T07:00')),
    ];
    expect(eventsOfDay(all, '2026-06-03').map((e) => e.title)).toEqual(['festa', 'alba', 'sera']);
    expect(eventsOfDay(all, '2026-06-04').map((e) => e.title)).toEqual(['sera']);
  });
  it('affianca quelli che si accavallano e solo quelli', () => {
    const g = '2026-06-03';
    const p = places(
      [
        ev('a', l(`${g}T09:00`), l(`${g}T11:00`)),
        ev('b', l(`${g}T10:00`), l(`${g}T12:00`)),
        ev('c', l(`${g}T11:00`), l(`${g}T11:30`)),
        ev('d', l(`${g}T15:00`), l(`${g}T15:00`)),
        ev('notte', l(`${g}T23:00`), l('2026-06-04T03:00')),
      ],
      g,
    );
    expect(p.map((x) => [x.event.title, x.from, x.to, x.column, x.columns])).toEqual([
      ['a', 540, 660, 0, 2],
      ['b', 600, 720, 1, 2],
      ['c', 660, 690, 0, 2],
      ['d', 900, 920, 0, 1],
      ['notte', 1380, 1440, 0, 1],
    ]);
    expect(places([ev('notte', l(`${g}T23:00`), l('2026-06-04T03:00'))], '2026-06-04')[0]).toMatchObject({
      from: 0,
      to: 180,
    });
  });
  it('gli indirizzi pronti sono tutti cifrati', () => {
    for (const s of SERVICES) if (s.url) expect(s.url).toMatch(/^https:\/\//);
    expect(new Set(SERVICES.map((s) => s.id)).size).toBe(SERVICES.length);
    // With a Yahoo mailbox the calendar offers the same address.
    const y = SERVICES.find((s) => s.id === 'yahoo');
    expect([y?.kind, y?.url, y?.domains]).toEqual([
      'caldav',
      'https://caldav.calendar.yahoo.com/',
      PROVIDERS.find((f) => f.id === 'yahoo')!.domains,
    ]);
  });
});

describe('periodo di una vista', () => {
  it('è quello che la pagina chiede prima del clic: settimane intere, fine compresa', () => {
    expect(viewDays('settimana', '2026-06-17')).toHaveLength(7);
    expect(viewDays('elenco', '2026-06-17')).toHaveLength(LIST_DAYS);
    const month = viewDays('mese', '2026-06-17');
    expect(month[0]).toBe('2026-06-01');
    const [from, to] = period(month);
    expect(new Date(from)).toEqual(dateOf('2026-06-01'));
    expect(new Date(to)).toEqual(dateOf(addDays(month.at(-1)!, 1)));
  });
});
