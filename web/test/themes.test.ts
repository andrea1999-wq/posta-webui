import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { TEMI } from '../src/themes';

const css = fs.readFileSync(path.resolve(import.meta.dirname, '../src/styles.css'), 'utf8');
const rust = process.env.POSTA_TYPES_RS ?? path.resolve(import.meta.dirname, '../../../motore/src/types.rs');
const luce = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)).reduce((s, c, i) => s + c * [0.2126, 0.7152, 0.0722][i]!, 0);
const contrasto = (a: string, b: string) => { const [x, y] = [luce(a), luce(b)].sort((m, n) => n - m); return (x! + 0.05) / (y! + 0.05); };

describe('temi', () => {
  it.each(Object.keys(TEMI).filter((t) => t !== 'light' && t !== 'dark') as (keyof typeof TEMI)[])('%s: ha i suoi colori, uguali al campione, e si legge', (t) => {
    const blocco = css.split(`[data-tema='${t}'] {`)[1]!.split('}')[0]!;
    const base = css.split(TEMI[t].base === 'dark' ? "[data-theme='dark'] {" : ':root {')[1]!.split('}')[0]!;
    const v = (n: string) => (blocco.match(new RegExp(`--${n}: (#[0-9a-f]{6})`)) ?? base.match(new RegExp(`--${n}: (#[0-9a-f]{6})`)))![1]!;
    expect(v('bg')).toBe(TEMI[t].campione[0]);
    for (const n of ['text', 'text-2', 'muted', 'accent']) expect(contrasto(v(n), v('surface')), n).toBeGreaterThan(4.5);
    const fondo = blocco.match(/--tema-fondo: (#[0-9a-f]{6})/)?.[1];
    if (fondo) expect(contrasto('#ffffff', fondo)).toBeGreaterThan(4.5);
  });
  it.skipIf(!fs.existsSync(rust))('il server accetta gli stessi temi', () => {
    const riga = fs.readFileSync(rust, 'utf8').split('\n').find((r) => r.includes('contains(&self.theme.as_str())'))!;
    expect([...riga.split(']')[0]!.matchAll(/"(\w+)"/g)].map((m) => m[1]).sort()).toEqual(['system', ...Object.keys(TEMI)].sort());
  });
});
