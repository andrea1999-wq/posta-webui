import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

// The desktop app carries its own copy of PDF.js: updating one without the other would leave an old one there, with its holes.
// In the website's own repository there is no app: nothing to compare.
describe.skipIf(!existsSync(path.resolve(import.meta.dirname, '../../app/pdf')))('PDF.js in the desktop app', () => {
  const da = path.dirname(createRequire(import.meta.url).resolve('pdfjs-dist/package.json'));
  const qui = path.resolve(import.meta.dirname, '../../app/pdf/lib');
  const uguale = (a: string, b = a) => expect(readFileSync(path.join(qui, a)).equals(readFileSync(path.join(da, b))), a).toBe(true);
  it('is the same as the site\'s', () => {
    for (const f of ['pdf.min.mjs', 'pdf.worker.min.mjs']) uguale(f, `legacy/build/${f}`);
    uguale('LICENSE');
    for (const d of ['cmaps', 'standard_fonts', 'wasm']) for (const f of readdirSync(path.join(qui, d))) uguale(`${d}/${f}`);
    for (const d of ['cmaps', 'standard_fonts']) expect(readdirSync(path.join(qui, d))).toEqual(readdirSync(path.join(da, d)));
  });
});
