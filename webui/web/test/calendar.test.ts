import { describe, expect, it } from 'vitest';
import { FORNITORI } from '../src/mailboxes/accountForm';
import { eventiDelGiorno, giorniEvento, giorniMese, giorniSettimana, lunedi, piuGiorni, piuMesi, posti, dataDi, giorniVista, GIORNI_ELENCO, periodo } from '../src/calendar/calendar';
import { SERVIZI } from '../src/calendar/services';
import { ev, l } from './event';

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
  it('gli indirizzi pronti sono tutti cifrati', () => {
    for (const s of SERVIZI) if (s.url) expect(s.url).toMatch(/^https:\/\//);
    expect(new Set(SERVIZI.map((s) => s.id)).size).toBe(SERVIZI.length);
    // With a Yahoo mailbox the calendar offers the same address.
    const y = SERVIZI.find((s) => s.id === 'yahoo');
    expect([y?.kind, y?.url, y?.domini]).toEqual(['caldav', 'https://caldav.calendar.yahoo.com/', FORNITORI.find((f) => f.id === 'yahoo')!.domini]);
  });
});

describe('periodo di una vista', () => {
  it('è quello che la pagina chiede prima del clic: settimane intere, fine compresa', () => {
    expect(giorniVista('settimana', '2026-06-17')).toHaveLength(7);
    expect(giorniVista('elenco', '2026-06-17')).toHaveLength(GIORNI_ELENCO);
    const mese = giorniVista('mese', '2026-06-17');
    expect(mese[0]).toBe('2026-06-01');
    const [da, a] = periodo(mese);
    expect(new Date(da)).toEqual(dataDi('2026-06-01'));
    expect(new Date(a)).toEqual(dataDi(piuGiorni(mese.at(-1)!, 1)));
  });
});
