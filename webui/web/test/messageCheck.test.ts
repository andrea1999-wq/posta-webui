import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { CheckButton, daMostrare } from '../src/reading/components/MessageCheck';

describe('controllo automatico di un messaggio', () => {
  it('si apre da solo con l’arancione e con il rosso, non con il verde', () => {
    expect(daMostrare(false, false)).toBe(false);
    expect((['ok', 'warning', 'danger'] as const).map((verdict) => daMostrare(false, false, { verdict }))).toEqual([false, true, true]);
  });
  it('chiuso resta chiuso, ma il pulsante mostra sempre l’esito', () => {
    for (const verdict of ['warning', 'danger'] as const) expect(daMostrare(false, true, { verdict })).toBe(false);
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
