import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { THEMES } from '../src/appearance/themes';
import { css } from './css';
const rust = path.resolve(import.meta.dirname, '../../../server/src/base/types.rs');
const luminance = (h: string) =>
  [1, 3, 5]
    .map((i) => parseInt(h.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    .reduce((s, c, i) => s + c * [0.2126, 0.7152, 0.0722][i]!, 0);
const contrast = (a: string, b: string) => {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m);
  return (x! + 0.05) / (y! + 0.05);
};

describe('temi', () => {
  it.each(Object.keys(THEMES).filter((t) => t !== 'light' && t !== 'dark') as (keyof typeof THEMES)[])(
    '%s: ha i suoi colori, uguali al campione, e si legge',
    (t) => {
      const block = css.split(`[data-tema='${t}'] {`)[1]!.split('}')[0]!;
      const base = css.split(THEMES[t].base === 'dark' ? "[data-theme='dark'] {" : ':root {')[1]!.split('}')[0]!;
      const v = (n: string) =>
        (block.match(new RegExp(`--${n}: (#[0-9a-f]{6})`)) ?? base.match(new RegExp(`--${n}: (#[0-9a-f]{6})`)))![1]!;
      expect(v('bg')).toBe(THEMES[t].swatch[0]);
      for (const n of ['text', 'text-2', 'muted', 'accent'])
        expect(contrast(v(n), v('surface')), n).toBeGreaterThan(4.5);
      const background = block.match(/--tema-fondo: (#[0-9a-f]{6})/)?.[1];
      if (background) expect(contrast('#ffffff', background)).toBeGreaterThan(4.5);
    },
  );
  it('il server accetta gli stessi temi', () => {
    const accepted = /\[([^\]]+)\]\s*\.contains\(&self\.theme\.as_str\(\)\)/.exec(fs.readFileSync(rust, 'utf8'))![1]!;
    expect([...accepted.matchAll(/"(\w+)"/g)].map((m) => m[1]).sort()).toEqual(
      ['system', ...Object.keys(THEMES)].sort(),
    );
  });
});
