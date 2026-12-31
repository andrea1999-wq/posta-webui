import { readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import type { Plugin } from 'vite';

/** What PDF.js asks for only when a document needs it: fonts not included in it, Asian texts, two kinds of scanned images. No WebAssembly: the page's rules don't allow it. */
export const filePdf = (): Plugin => ({
  name: 'posta-pdf-files',
  apply: 'build',
  generateBundle() {
    const P = path.dirname(createRequire(import.meta.url).resolve('pdfjs-dist/package.json'));
    const put = (from: string, f: string) =>
      this.emitFile({
        type: 'asset',
        fileName: `pdf/${from ? `${from}/` : ''}${f}`,
        source: readFileSync(path.join(P, from, f)),
      });
    put('', 'LICENSE');
    for (const from of ['cmaps', 'standard_fonts']) for (const f of readdirSync(path.join(P, from))) put(from, f);
    for (const f of readdirSync(path.join(P, 'wasm')))
      if (f.endsWith('_nowasm_fallback.js') || /^LICENSE.*(JBIG2|OPENJPEG)$/.test(f)) put('wasm', f);
  },
});
