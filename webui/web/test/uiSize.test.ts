import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { scalaSchermo } from '../scaleFonts';
import { scalaValida } from '../src/appearance/uiSize';
import { SABBIERA } from '../src/reading/components/MessageFrame';
import { conRotella, entroZoom, nuovoScorrimento } from '../src/appearance/pinch';
import { css } from './css';

const leggi = (f: string) => fs.readFileSync(path.resolve(import.meta.dirname, '..', f), 'utf8');

describe('dimensione dell\'interfaccia', () => {
  it('accetta solo i valori della barra', () => {
    expect([null, '', '79', '131', '99.5', 'x', '80', '130'].map(scalaValida)).toEqual([100, 100, 100, 100, 100, 100, 80, 130]);
  });
  it('le misure dello schermo restano quelle dello schermo', () => {
    expect(scalaSchermo('.a { height: 100dvh; width: min(330px, 86vw); }')).toBe('.a { height: calc(100dvh / var(--scala-vista, 1)); width: min(330px, calc(86vw / var(--scala-vista, 1))); }');
    expect(scalaSchermo('.a { max-height: calc(100dvh - 32px) }')).toBe('.a { max-height: calc(calc(100dvh / var(--scala-vista, 1)) - 32px) }');
    expect(scalaSchermo('@media (max-width: 90vw) { .a { color: red; } }')).toBe('@media (max-width: 90vw) { .a { color: red; } }');
    expect(scalaSchermo(css).replace(/calc\([\d.]+[a-z]+ \/ var\(--scala-vista, 1\)\)/g, '').match(/:[^;{}]*[\d.]+(dvh|svh|lvh|vh|vw|vmax)\b[^;{}]*;/g)).toBeNull();
  });
});

describe('zoom con le dita', () => {
  it('la pagina sta ferma', () => {
    expect(leggi('index.html')).toContain('user-scalable=no');
    expect(css).toMatch(/html \{[^}]*touch-action: pan-x pan-y/);
  });
  it('il messaggio si ingrandisce fra 0,5 e 4, tenendo fermo ciò che è sotto le dita', () => {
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
  it('nel riquadro del messaggio i programmi restano vietati', () => {
    expect(SABBIERA).not.toContain('allow-scripts');
  });
});

describe('menu e finestre', () => {
  it('nei temi scuri prendono il colore dal tema, non uno fisso', () => {
    expect(css).toMatch(/\[data-theme='dark'\] \.menu,[^{]*\{ background: var\(--rialzo\); \}/);
    expect(css).toContain('--rialzo: color-mix(in srgb, var(--text) 5%, var(--surface))');
  });
  it('i tasti delle newsletter restano affiancati anche con l\'interfaccia grande', () => {
    expect(css).toMatch(/\.notice-tasti \{ display: flex;(?![^}]*flex-wrap)/);
    expect(css).toMatch(/\.notice-tasti > \.btn \{[^}]*white-space: normal/);
  });
  it('le categorie sono staccate dalle voci sopra', () => expect(css).toMatch(/\.nav-gruppo\.generali \+ \.nav-gruppo\.generali \{ margin-top/));
});
