import { describe, expect, it } from 'vitest';
import { SECTIONS, directionOf } from '../src/settings/components/sections';

describe('sezioni delle impostazioni', () => {
  it('ognuna ha nome, descrizione e un colore tutto suo', () => {
    expect(SECTIONS.map((x) => x.id)).toEqual([
      'aspetto',
      'elenco',
      'lettura',
      'scrittura',
      'firme',
      'risposte',
      'filtri',
      'notifiche',
      'calendario',
      'sicurezza',
      'trasferimenti',
      'assistenti',
      'utenti',
      'accessi',
    ]);
    expect(new Set(SECTIONS.map((x) => x.color)).size).toBe(SECTIONS.length);
    for (const x of SECTIONS) expect(x.name && x.description).toBeTruthy();
  });
  it('l’icona bianca si legge sul colore', () => {
    const luminance = (h: string) =>
      [1, 3, 5]
        .map((i) => parseInt(h.slice(i, i + 2), 16) / 255)
        .map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
        .reduce((t, c, i) => t + c * [0.2126, 0.7152, 0.0722][i]!, 0);
    for (const x of SECTIONS) expect(1.05 / (luminance(x.color) + 0.05), x.id).toBeGreaterThan(4);
  });
  it('la pagina scorre dalla parte della sezione scelta', () => {
    expect(directionOf('aspetto', 'filtri')).toBe('avanti');
    expect(directionOf('accessi', 'elenco')).toBe('indietro');
  });
});
