import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { Separator } from '../src/appearance/components/PaneDivider';
import { within, readWidths } from '../src/appearance/paneWidths';
import { css } from './css';

describe('larghezza dei riquadri', () => {
  it('resta entro i limiti, così nessun riquadro sparisce', () => {
    expect([within('menu', 10), within('menu', 300.4), within('menu', 9999)]).toEqual([180, 300, 420]);
    expect([within('lista', 10), within('lista', 9999)]).toEqual([280, 800]);
  });
  it('le classi del bordo sono solo sue: con quella dei menu a comparsa finiva fuori posto', () => {
    for (const which of ['menu', 'lista'] as const) {
      const [before, own] = /class="(\S+) (\S+)"/
        .exec(renderToStaticMarkup(createElement(Separator, { which })))!
        .slice(1);
      for (const r of css.matchAll(new RegExp(`^.*\\.${own}\\b.*$`, 'gm'))) expect(r[0]).toContain(`.${before}`);
      expect(css).toContain(`.${before}.${own} { grid-column`);
    }
  });
  it('di quello che è salvato tiene solo ciò che ha senso', () => {
    expect(readWidths('{"menu":250,"lista":5000,"altro":3}')).toEqual({ menu: 250, lista: 800 });
    for (const v of [null, '', 'boh', 'null', '[]', '{"menu":"300"}', '{"menu":null}'])
      expect(readWidths(v), String(v)).toEqual({});
  });
});
