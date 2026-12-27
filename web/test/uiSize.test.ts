import fs from 'node:fs';
import path from 'node:path';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { SANDBOX } from '../src/components/MessageFrame';
import { conRotella, entroZoom, nuovoScorrimento } from '../src/pinch';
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

describe('zoom con le dita', () => {
  const leggi = (f: string) => fs.readFileSync(path.resolve(import.meta.dirname, '..', f), 'utf8');
  it('la pagina sta ferma', () => {
    expect(leggi('index.html')).toContain('user-scalable=no');
    expect(leggi('src/styles.css')).toMatch(/html \{[^}]*touch-action: pan-x pan-y/);
  });
  it('il messaggio si ingrandisce tenendo fermo ciò che è sotto le dita', () => {
    expect([0.2, 1, 2.5, 9].map(entroZoom)).toEqual([0.5, 1, 2.5, 4]);
    expect(nuovoScorrimento(100, 50, 1, 2)).toBe(250);
    expect(nuovoScorrimento(nuovoScorrimento(100, 50, 1, 2), 50, 2, 1)).toBe(100);
  });
  it('touchpad e rotella ingrandiscono poco per volta', () => {
    expect(conRotella(1, -10, 0)).toBeGreaterThan(1);
    expect(conRotella(1, 10, 0)).toBeLessThan(1);
    expect(conRotella(1, -120, 0)).toBeCloseTo(conRotella(1, -3, 1));
    expect(conRotella(4, -25, 0)).toBe(4);
  });
  it('nel riquadro del messaggio i programmi restano vietati', () => expect(SANDBOX).not.toContain('allow-scripts'));
});
