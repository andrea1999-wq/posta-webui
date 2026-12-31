import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { readSize, tableHtml } from '../src/writing/formatting';

/** Only a real browser knows what its commands do to the text: the cases are in formatting.page.js and pictures.page.js. */
const here = (f: string) => readFileSync(fileURLToPath(new URL(f, import.meta.url)), 'utf8');
const browser = [process.env.BROWSER_PROVE, '/usr/bin/google-chrome', '/usr/bin/chromium'].find(
  (x) => x && existsSync(x),
);

function inTheBrowser(): [string, string][] {
  // One after the other in the same page, so they need no imports.
  const js = ['formatting', 'pictures', 'pictureFrame']
    .map((x) => stripTypeScriptTypes(here(`../src/writing/${x}.ts`).replace(/^import [^;]*;$/gm, '')))
    .join('\n');
  const dir = mkdtempSync(join(tmpdir(), 'posta-'));
  try {
    const page = join(dir, 'page.html');
    writeFileSync(
      page,
      `<!doctype html><meta charset="utf-8"><style>.picture-frame, .picture-drop { position: absolute }</style><input id="other"><div style="position:relative;width:600px"><div id="text" contenteditable style="font:15px sans-serif;color:#000"></div></div><script type="application/json" id="results"></script><script type="module">${js}\n${here('formatting.page.js')}\n${here('pictures.page.js')}\n${here('pages.end.js')}</script>`,
    );
    const out = execFileSync(
      browser!,
      [
        '--headless=new',
        '--no-sandbox',
        '--disable-gpu',
        `--user-data-dir=${dir}`,
        '--virtual-time-budget=20000',
        '--dump-dom',
        `file://${page}`,
      ],
      { encoding: 'utf8', timeout: 60_000, stdio: ['ignore', 'pipe', 'ignore'] },
    );
    return JSON.parse(/id="results">(.*?)<\/script>/s.exec(out)?.[1] || '[]') as [string, string][];
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
  }
}

describe('barra di scrittura', () => {
  it('capisce una grandezza scritta a mano', () => {
    expect(['18', ' 12,6 ', '3', '900', '', 'x'].map(readSize)).toEqual([18, 13, 6, 120, null, null]);
  });
  it('le tabelle hanno i bordi scritti dentro: chi riceve non ha il nostro foglio di stile', () => {
    expect(tableHtml(2, 3).match(/<td style="border:1px solid/g)).toHaveLength(6);
  });
  // On GitHub the browser is always there: missing, it's an error and not something to skip.
  it.skipIf(!browser && !process.env.CI)(
    'fa quello che dice, in un browser vero',
    () => {
      const results = inTheBrowser();
      expect(results.length).toBeGreaterThan(20);
      expect(results.filter(([, error]) => error)).toEqual([]);
    },
    90_000,
  );
});
