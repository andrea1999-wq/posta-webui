import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { canReport, CheckButton, toShow } from '../src/reading/components/MessageCheck';

describe('controllo automatico di un messaggio', () => {
  it('si apre da solo con l’arancione e con il rosso, non con il verde', () => {
    expect(toShow(false, false)).toBe(false);
    expect((['ok', 'warning', 'danger'] as const).map((verdict) => toShow(false, false, { verdict }))).toEqual([
      false,
      true,
      true,
    ]);
  });
  it('chiuso resta chiuso, ma il pulsante mostra sempre l’esito', () => {
    for (const verdict of ['warning', 'danger'] as const) expect(toShow(false, true, { verdict })).toBe(false);
    for (const verdict of ['ok', 'warning', 'danger'] as const) expect(toShow(true, true, { verdict })).toBe(true);
  });
  it('un avviso si segnala come sbagliato e si ritira; con un server vecchio no', () => {
    expect(canReport({ verdict: 'warning', reported: false })).toBe(true);
    expect(canReport({ verdict: 'ok', reported: true })).toBe(true);
    expect(canReport({ verdict: 'ok', reported: false })).toBe(false);
    for (const verdict of ['ok', 'warning', 'danger'] as const) expect(canReport({ verdict })).toBe(false);
  });
  it('lo scudo ha il colore dell’esito, e lo dice anche a parole', () => {
    const shield = (verdict?: 'ok' | 'warning' | 'danger') =>
      renderToStaticMarkup(
        createElement(CheckButton, { check: verdict && { verdict }, open: false, onClick: () => {} }),
      );
    expect(shield()).toMatch(/class="icon-btn check-btn +" title="Controlla se/);
    for (const [v, t] of [
      ['ok', 'Non ho trovato niente di sospetto'],
      ['warning', 'Fai attenzione'],
      ['danger', 'Questo messaggio è pericoloso'],
    ] as const) {
      expect(shield(v)).toContain(`check-btn ${v} `);
      expect(shield(v)).toContain(`title="${t}"`);
    }
  });
});
