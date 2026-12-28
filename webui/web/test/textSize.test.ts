import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { buildSrcdoc } from '../../shared/srcdoc';
import { scala } from '../scaleFonts';
import { RIGHE, righeValide, TELEFONO } from '../src/appearance/previewLines';
import { DIMENSIONI, valida } from '../src/appearance/textSize';

const css = fs.readFileSync(path.resolve(import.meta.dirname, '../src/styles.css'), 'utf8');

describe('dimensione del testo', () => {
  it('moltiplica i caratteri e nient\'altro', () => {
    expect(scala('.a { height: 44px; font-size: 14.5px; --font: x; }')).toBe('.a { height: 44px; font-size: calc(14.5px * var(--testo, 1)); --font: x; }');
    expect(scala('.a { font: 700 18px/1.3 var(--font-title) }')).toBe('.a { font: 700 calc(18px * var(--testo, 1))/1.3 var(--font-title) }');
    expect(scala('.a { font-size: clamp(20px, 6vw, 26px); }')).toBe('.a { font-size: clamp(calc(20px * var(--testo, 1)), 6vw, calc(26px * var(--testo, 1))); }');
    expect(scala('.a { font-weight: 600; line-height: 20px; }')).toBe('.a { font-weight: 600; line-height: 20px; }');
  });
  it('nel foglio di stile non resta nessun carattere in pixel fissi', () => {
    const resto = scala(css).replace(/calc\([\d.]+px \* var\(--testo, 1\)\)/g, '');
    expect(resto.match(/(?<![\w-])font(-size)?\s*:[^;{}]*\dpx/g)).toBeNull();
  });
  it('sul telefono i campi non scendono sotto i 16 pixel veri, o l\'iPhone ingrandisce la pagina', () => {
    for (const r of ['.editor-content { font-size:', '.login-form .input {', '.input.grande {']) expect(css.split('\n').find((x) => x.includes(r)), r).toContain('max(1rem, 16px)');
  });
  it('un valore sconosciuto vale come normale', () => {
    expect([null, '', 'toString', 'enorme', 'grande'].map(valida)).toEqual(['normale', 'normale', 'normale', 'normale', 'grande']);
    expect(DIMENSIONI.normale).toBe(1);
  });
  it('ingrandisce anche i messaggi', () => {
    const p = { background: '#fff', text: '#000', muted: '#666', link: '#00f', border: '#ccc' };
    const f = (scala?: number) => buildSrcdoc({ html: '<p>x</p>', css: '', mode: 'light', palette: p, scala });
    expect(f(1.15)).toContain('body { zoom: 1.15; }');
    expect(f(1)).toBe(f());
    expect(f()).not.toContain('zoom');
  });
  it('su foglio chiaro le regole per il tema scuro della mail non valgono, al buio sì', () => {
    const p = { background: '#101010', text: '#eee', muted: '#666', link: '#00f', border: '#ccc' };
    const css = ':root { color-scheme: light dark } @media (prefers-color-scheme: dark) { p { color: white !important } } @media screen and ( Prefers-Color-Scheme:LIGHT ) { p { margin: 0 } }';
    const f = (mode: 'light' | 'paper' | 'dark') => buildSrcdoc({ html: '<p>x</p>', css, mode, palette: p });
    for (const m of ['light', 'paper'] as const) {
      expect(f(m)).not.toContain('light dark');
      expect(f(m)).toContain('@media (max-width: 0px) { p { color: white');
      expect(f(m)).toContain('@media screen and (min-width: 0px) { p { margin');
    }
    expect(f('dark')).toContain('prefers-color-scheme: dark');
  });
  it('su foglio chiaro lo sfondo del messaggio vince sul nostro, al buio vince il nostro', () => {
    const p = { background: '#101010', text: '#eee', muted: '#666', link: '#00f', border: '#ccc' };
    const f = (mode: 'light' | 'paper' | 'dark') => buildSrcdoc({ html: '<p>x</p>', css: 'body { background: navy; }', mode, palette: p });
    for (const m of ['light', 'paper'] as const) expect(f(m).indexOf('navy')).toBeGreaterThan(f(m).indexOf('background: #ffffff'));
    expect(f('dark').indexOf('navy')).toBeLessThan(f('dark').indexOf('html, body { background: #101010'));
  });
});

describe('righe di anteprima', () => {
  it('da nessuna a cinque; ciò che non si conosce vale come non scelto', () => {
    expect(RIGHE.map((n) => righeValide(String(n)))).toEqual([...RIGHE]);
    expect([null, '', '6', '-1', '2.5', 'tante'].map(righeValide)).toEqual([null, null, null, null, null, null]);
  });
  it('il foglio di stile le segue, e senza scelta sul telefono ne mostra due', () => {
    expect(css).toMatch(/:root\[data-righe\] \.row-snippet \{[^}]*-webkit-line-clamp: var\(--righe\)/);
    expect(css).toMatch(/:root\[data-righe="0"\] \.row-snippet \{ display: none; \}/);
    const telefono = css.slice(css.lastIndexOf('@media', css.indexOf('-webkit-line-clamp: 2;')));
    expect(telefono.startsWith(`@media ${TELEFONO}`)).toBe(true);
  });
});
