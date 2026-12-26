import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { CheckButton, daMostrare } from '../src/components/MessageCheck';

describe('controllo automatico di un messaggio', () => {
  it('si fa vedere da solo solo se c’è un pericolo vero', () => {
    expect(daMostrare(false, false)).toBe(false);
    expect((['ok', 'warning', 'danger'] as const).map((verdict) => daMostrare(false, false, { verdict }))).toEqual([false, false, true]);
  });
  it('chiuso resta chiuso, ma il pulsante mostra sempre l’esito', () => {
    expect(daMostrare(false, true, { verdict: 'danger' })).toBe(false);
    for (const verdict of ['ok', 'warning', 'danger'] as const) expect(daMostrare(true, true, { verdict })).toBe(true);
  });
  it('lo scudo ha il colore dell’esito, e lo dice anche a parole', () => {
    const scudo = (verdict?: 'ok' | 'warning' | 'danger') => renderToStaticMarkup(createElement(CheckButton, { check: verdict && { verdict }, open: false, onClick: () => {} }));
    expect(scudo()).toMatch(/class="icon-btn check-btn +" title="Controlla se/);
    for (const [v, t] of [['ok', 'Non ho trovato niente di sospetto'], ['warning', 'Fai attenzione'], ['danger', 'Questo messaggio è pericoloso']] as const) {
      expect(scudo(v)).toContain(`check-btn ${v} `);
      expect(scudo(v)).toContain(`title="${t}"`);
    }
  });
});
