import { readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { ATTESE, nomeAttesa, partenza } from '../src/writing/sendDelay';

describe("attesa dopo l'invio", () => {
  it('nelle impostazioni si legge in secondi o in minuti', () => {
    expect(ATTESE.map(nomeAttesa)).toEqual(['Non aspettare: parte subito', '5 secondi', '10 secondi', '20 secondi', '30 secondi', '40 secondi', '50 secondi', '1 minuto', '2 minuti', '5 minuti', '10 minuti']);
    expect(nomeAttesa(90)).toBe('90 secondi');
  });
  it('il conto alla rovescia non dice mai che è partito prima del tempo', () => {
    expect([90_000, 60_000, 29_001, 1000, 1, 0, -500].map(partenza)).toEqual(['Parte fra 1:30 minuti', 'Parte fra 60 secondi', 'Parte fra 30 secondi', 'Parte fra 1 secondo', 'Parte fra 1 secondo', 'Sta partendo…', 'Sta partendo…']);
  });
});

describe('Programma l’invio', () => {
  it('le regole della barra in fondo non toccano le voci del riquadro, che uscivano dallo schermo', () => {
    const css = readFileSync(path.join(import.meta.dirname, '../src/styles.css'), 'utf8');
    expect(css).toContain('.composer-foot > .grow');
    expect(css).not.toMatch(/\.composer-foot \.grow/);
  });
});
