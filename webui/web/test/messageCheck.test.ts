import { describe, expect, it } from 'vitest';
import { daMostrare } from '../src/components/MessageCheck';

describe('controllo automatico di un messaggio', () => {
  it('si fa vedere da solo solo se c’è un pericolo vero', () => {
    expect(daMostrare(false, false)).toBe(false);
    expect((['ok', 'warning', 'danger'] as const).map((verdict) => daMostrare(false, false, { verdict }))).toEqual([false, false, true]);
  });
  it('chiuso resta chiuso, ma il pulsante mostra sempre l’esito', () => {
    expect(daMostrare(false, true, { verdict: 'danger' })).toBe(false);
    for (const verdict of ['ok', 'warning', 'danger'] as const) expect(daMostrare(true, true, { verdict })).toBe(true);
  });
});
