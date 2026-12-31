import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { decide } from '../src/core/language';
import de from '../src/core/i18n/de.json';
import en from '../src/core/i18n/en.json';

const SRC = path.join(import.meta.dirname, '../src');

/** From after the backtick: the text with {0} in place of the values, and where it ends. */
function read(s: string, i: number): [string, number] {
  let k = '';
  let n = 0;
  for (;;) {
    if (s[i] === '`') return [k, i + 1];
    if (s[i] === '\\') {
      k += s[i + 1];
      i += 2;
    } else if (s.startsWith('${', i)) {
      k += `{${n++}}`;
      i += 2;
      for (let braces = 0; braces || s[i] !== '}';) {
        if (s[i] === '`') i = read(s, i + 1)[1];
        else braces += { '{': 1, '}': -1 }[s[i++]!] ?? 0;
      }
      i++;
    } else k += s[i++];
  }
}
const keys = (s: string) => [...s.matchAll(/\btrn?`/g)].map((m) => read(s, m.index + m[0].length)[0]);
const used = new Set(
  readdirSync(SRC, { recursive: true, encoding: 'utf8' })
    .filter((f) => /\.tsx?$/.test(f) && path.basename(f) !== 'language.ts')
    .flatMap((f) => keys(readFileSync(path.join(SRC, f), 'utf8'))),
);
const placeholder = (s: string) => (s.match(/\{\d\}/g) ?? []).sort().join();

describe('lingue', () => {
  it('vale la scelta, poi la prima lingua del dispositivo che Posta conosce, poi l’inglese', () => {
    expect(decide(null, ['it-IT', 'en'])).toEqual({ language: 'it', local: 'it-IT' });
    expect(decide(null, ['fr-FR', 'de-CH', 'en'])).toEqual({ language: 'de', local: 'de-CH' });
    expect(decide(null, ['fr'])).toEqual({ language: 'en', local: 'en-GB' });
    expect(decide(null, [])).toEqual({ language: 'en', local: 'en-GB' });
    expect(decide('de', ['it-IT'])).toEqual({ language: 'de', local: 'de-DE' });
    expect(decide('altro', ['en-US'])).toEqual({ language: 'en', local: 'en-US' });
  });

  it.each([
    ['inglese', en],
    ['tedesco', de],
  ])('%s: ogni testo è tradotto, nessuno avanza, i valori ci sono tutti', (_, texts: Record<string, string>) => {
    expect(used.size).toBeGreaterThan(500);
    expect([...used].filter((k) => !texts[k]?.trim())).toEqual([]);
    expect(Object.keys(texts).filter((k) => !used.has(k))).toEqual([]);
    expect(Object.entries(texts).filter(([k, t]) => placeholder(k) !== placeholder(t))).toEqual([]);
  });
});

it('ciò che si carica prima della lingua non legge testi mentre si carica', () => {
  // main.tsx is read before the chosen language is ready: a text in a constant there would stay in Italian for good.
  const src = path.resolve(import.meta.dirname, '../src');
  const seen = new Set<string>();
  const visit = (f: string) => {
    if (seen.has(f)) return;
    seen.add(f);
    for (const m of readFileSync(f, 'utf8').matchAll(/^import (?!type )[^;]*? from '(\.[^']+)';$/gm)) {
      const t = ['.ts', '.tsx'].map((e) => path.resolve(path.dirname(f), m[1]! + e)).find((x) => existsSync(x));
      if (t) visit(t);
    }
  };
  visit(path.join(src, 'main.tsx'));
  expect(seen.size).toBeGreaterThan(8);
  const early = [...seen].flatMap((f) =>
    readFileSync(f, 'utf8')
      .split('\n')
      .filter((r) => /^(export )?const .*tr`/.test(r) && !r.includes('=>'))
      .map((r) => `${path.relative(src, f)}: ${r}`),
  );
  expect(early).toEqual([]);
});
