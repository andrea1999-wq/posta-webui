import { readFileSync } from 'node:fs';
import path from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { Separatore } from '../src/appearance/components/PaneDivider';
import { entro, leggiLarghezze } from '../src/appearance/paneWidths';

describe('larghezza dei riquadri', () => {
  it('resta entro i limiti, così nessun riquadro sparisce', () => {
    expect([entro('menu', 10), entro('menu', 300.4), entro('menu', 9999)]).toEqual([180, 300, 420]);
    expect([entro('lista', 10), entro('lista', 9999)]).toEqual([280, 800]);
  });
  it('le classi del bordo sono solo sue: con quella dei menu a comparsa finiva fuori posto', () => {
    const css = readFileSync(path.join(import.meta.dirname, '../src/styles.css'), 'utf8');
    for (const quale of ['menu', 'lista'] as const) {
      const [prima, sua] = /class="(\S+) (\S+)"/.exec(renderToStaticMarkup(createElement(Separatore, { quale })))!.slice(1);
      for (const r of css.matchAll(new RegExp(`^.*\\.${sua}\\b.*$`, 'gm'))) expect(r[0]).toContain(`.${prima}`);
      expect(css).toContain(`.${prima}.${sua} { grid-column`);
    }
  });
  it('di quello che è salvato tiene solo ciò che ha senso', () => {
    expect(leggiLarghezze('{"menu":250,"lista":5000,"altro":3}')).toEqual({ menu: 250, lista: 800 });
    for (const v of [null, '', 'boh', 'null', '[]', '{"menu":"300"}', '{"menu":null}']) expect(leggiLarghezze(v), String(v)).toEqual({});
  });
});
