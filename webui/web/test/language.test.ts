import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { decidi } from '../src/core/language';
import de from '../src/core/i18n/de.json';
import en from '../src/core/i18n/en.json';

const SRC = path.join(import.meta.dirname, '../src');

/** From after the backtick: the text with {0} in place of the values, and where it ends. */
function leggi(s: string, i: number): [string, number] {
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
      for (let graffe = 0; graffe || s[i] !== '}'; ) {
        if (s[i] === '`') i = leggi(s, i + 1)[1];
        else graffe += { '{': 1, '}': -1 }[s[i++]!] ?? 0;
      }
      i++;
    } else k += s[i++];
  }
}
const chiavi = (s: string) => [...s.matchAll(/\btrn?`/g)].map((m) => leggi(s, m.index + m[0].length)[0]);
const usate = new Set(
  readdirSync(SRC, { recursive: true, encoding: 'utf8' })
    .filter((f) => /\.tsx?$/.test(f) && path.basename(f) !== 'language.ts')
    .flatMap((f) => chiavi(readFileSync(path.join(SRC, f), 'utf8'))),
);
const segnaposto = (s: string) => (s.match(/\{\d\}/g) ?? []).sort().join();

describe('lingue', () => {
  it('vale la scelta, poi la prima lingua del dispositivo che Posta conosce, poi l’inglese', () => {
    expect(decidi(null, ['it-IT', 'en'])).toEqual({ lingua: 'it', locale: 'it-IT' });
    expect(decidi(null, ['fr-FR', 'de-CH', 'en'])).toEqual({ lingua: 'de', locale: 'de-CH' });
    expect(decidi(null, ['fr'])).toEqual({ lingua: 'en', locale: 'en-GB' });
    expect(decidi(null, [])).toEqual({ lingua: 'en', locale: 'en-GB' });
    expect(decidi('de', ['it-IT'])).toEqual({ lingua: 'de', locale: 'de-DE' });
    expect(decidi('altro', ['en-US'])).toEqual({ lingua: 'en', locale: 'en-US' });
  });

  it.each([['inglese', en], ['tedesco', de]])('%s: ogni testo è tradotto, nessuno avanza, i valori ci sono tutti', (_, testi: Record<string, string>) => {
    expect(usate.size).toBeGreaterThan(500);
    expect([...usate].filter((k) => !testi[k]?.trim())).toEqual([]);
    expect(Object.keys(testi).filter((k) => !usate.has(k))).toEqual([]);
    expect(Object.entries(testi).filter(([k, t]) => segnaposto(k) !== segnaposto(t))).toEqual([]);
  });
});
