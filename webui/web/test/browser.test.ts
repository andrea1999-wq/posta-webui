import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { css } from './css';

/** What only a real browser can tell: where the style puts things, and what happens to the text being written. */
const browser = [process.env.BROWSER_PROVE, '/usr/bin/google-chrome', '/usr/bin/chromium'].find(
  (x) => x && existsSync(x),
);

/** Runs the script in a page and gives back what it leaves in `result`. */
function inTheBrowser(body: string, script: string): unknown {
  const dir = mkdtempSync(path.join(tmpdir(), 'posta-'));
  try {
    const page = path.join(dir, 'page.html');
    writeFileSync(
      page,
      `<!doctype html><meta charset="utf-8">${body}<script type="application/json" id="out"></script><script type="module">let result;\n${script}\ndocument.getElementById('out').textContent = JSON.stringify(result);</script>`,
    );
    const out = execFileSync(
      browser!,
      [
        '--headless=new',
        '--no-sandbox',
        '--disable-gpu',
        `--user-data-dir=${dir}`,
        '--window-size=1300,900',
        '--virtual-time-budget=10000',
        '--dump-dom',
        `file://${page}`,
      ],
      { encoding: 'utf8', timeout: 60_000, stdio: ['ignore', 'pipe', 'ignore'] },
    );
    return JSON.parse(/id="out">(.*?)<\/script>/s.exec(out)![1]!);
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
  }
}

// On GitHub the browser is always there: missing, it's an error and not something to skip.
describe.skipIf(!browser && !process.env.CI)('in un browser vero', () => {
  it('i luoghi trovati si vedono e si toccano, sul telefono come sul computer', () => {
    const page = `<!doctype html><style>${css}</style><div class="dialog"><div class="dialog-body"><div style="height:500px">Prima</div><div class="luogo"><input class="input"><div class="menu luoghi"><button type="button"><span class="grow">Via Prova 1</span></button><button type="button"><span class="grow">Via Prova 2</span></button></div></div><div style="height:700px">Dopo</div></div></div>`;
    const result = inTheBrowser(
      '',
      `
      const page = ${JSON.stringify(page).replaceAll('</', '<\\/')};
      result = [];
      for (const width of [390, 1200]) {
        const f = document.createElement('iframe');
        f.style = 'border:0;height:700px;width:' + width + 'px';
        f.srcdoc = page;
        await new Promise((ok) => { f.onload = ok; document.body.append(f); });
        const d = f.contentDocument;
        d.querySelector('.luogo').scrollIntoView({ block: 'start' });
        const seen = [...d.querySelectorAll('.luoghi button')].map((b) => {
          const r = b.getBoundingClientRect();
          return b.contains(d.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
        });
        const [field, list] = ['.luogo input', '.luoghi'].map((x) => d.querySelector(x).getBoundingClientRect());
        result.push([width, seen, list.top >= field.bottom - 1]);
      }`,
    );
    expect(result).toEqual([
      [390, [true, true], true],
      [1200, [true, true], true],
    ]);
  }, 90_000);

  it('la firma che arriva tardi prende il suo posto, e quella corretta a mano resta', () => {
    const choose = stripTypeScriptTypes(
      readFileSync(path.resolve(import.meta.dirname, '../src/signatures/choose.ts'), 'utf8').replace(
        /^import [^;]*;$/gm,
        '',
      ),
    );
    const result = inTheBrowser(
      '<div id="text"></div>',
      `${choose}
      const editor = document.getElementById('text');
      const sign = (html) => blockOf({ html }, false), none = blockOf(null, false);
      const after = (start, before, block) => { editor.innerHTML = start; followMailbox(editor, before, block); return editor.innerHTML; };
      result = [
        after('<div>Ciao</div>' + none, none, sign('Anna')),
        after('<div>Ciao</div>' + sign('Anna'), sign('Anna'), sign('Lavoro')),
        after('<div>Ciao</div>' + sign('Anna, corretta'), sign('Anna'), sign('Lavoro')),
      ];`,
    );
    const sign = (x: string) => `<div>Ciao</div><div class="posta-firma">${x}</div>`;
    expect(result).toEqual([sign('Anna'), sign('Lavoro'), sign('Anna, corretta')]);
  }, 90_000);
});
