import fs from 'node:fs';
import path from 'node:path';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { applicaScala, daSchermo, scalaOra, scalaValida, scegliScala } from '../src/uiSize';

describe('dimensione dell\'interfaccia', () => {
  const m = new Map<string, string>();
  const stile = new Map<string, string>();
  let chrome = true;
  beforeEach(() => {
    m.clear();
    stile.clear();
    vi.stubGlobal('localStorage', { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => m.set(k, v), removeItem: (k: string) => m.delete(k) });
    // As the browser does: 800px of screen, that Chrome enlarges with the page and Safari doesn't.
    const crea = () => {
      const e = { style: { cssText: '' }, remove: () => {}, getBoundingClientRect: () => ({ height: e.style.cssText.includes('100dvh') && chrome ? 800 * Number(stile.get('--scala')) : 800 }) };
      return e;
    };
    chrome = true;
    vi.stubGlobal('document', { createElement: crea, body: { append: () => {} }, documentElement: { toggleAttribute: () => true, style: { setProperty: (k: string, v: string) => stile.set(k, v), removeProperty: (k: string) => stile.delete(k) } } });
  });
  it('un valore strano vale come normale', () => {
    expect([null, '', 'x', '79', '131', '100.5', '80', '130'].map(scalaValida)).toEqual([100, 100, 100, 100, 100, 100, 80, 130]);
  });
  it('si ricorda la scelta e torna com\'era', () => {
    scegliScala(125);
    expect([scalaOra(), stile.get('--scala'), daSchermo(250)]).toEqual([125, '1.25', 200]);
    stile.clear();
    applicaScala();
    expect(stile.get('--scala')).toBe('1.25');
    scegliScala(100);
    expect([m.size, stile.size, daSchermo(250)]).toEqual([0, 0, 250]);
  });
  it('riconosce se il browser ingrandisce anche le misure dello schermo', () => {
    for (const [c, v] of [[true, '0.8'], [false, '1']] as const) {
      chrome = c;
      scegliScala(80);
      expect(stile.get('--scala-vista')).toBe(v);
    }
  });
  it('le misure dello schermo tengono conto della dimensione, o la pagina uscirebbe di sotto', () => {
    const css = fs.readFileSync(path.resolve(import.meta.dirname, '../src/styles.css'), 'utf8');
    expect(css.match(/\d(dvh|vh|vw)\b(?! \/ var\(--scala-vista, 1\))/g)).toBeNull();
  });
});
