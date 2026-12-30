import { describe, expect, it } from 'vitest';
import { SEZIONI, versoDi } from '../src/settings/components/sections';

describe('sezioni delle impostazioni', () => {
  it('ognuna ha nome, descrizione e un colore tutto suo', () => {
    expect(SEZIONI.map((x) => x.id)).toEqual(['aspetto', 'elenco', 'lettura', 'scrittura', 'firme', 'risposte', 'filtri', 'notifiche', 'calendario', 'sicurezza', 'trasferimenti', 'assistenti', 'utenti', 'accessi']);
    expect(new Set(SEZIONI.map((x) => x.colore)).size).toBe(SEZIONI.length);
    for (const x of SEZIONI) expect(x.nome && x.che).toBeTruthy();
  });
  it('l’icona bianca si legge sul colore', () => {
    const luce = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)).reduce((t, c, i) => t + c * [0.2126, 0.7152, 0.0722][i]!, 0);
    for (const x of SEZIONI) expect(1.05 / (luce(x.colore) + 0.05), x.id).toBeGreaterThan(4);
  });
  it('la pagina scorre dalla parte della sezione scelta', () => {
    expect(versoDi('aspetto', 'filtri')).toBe('avanti');
    expect(versoDi('accessi', 'elenco')).toBe('indietro');
  });
});
