import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOT = path.join(import.meta.dirname, '../../..');
const SERVER = path.join(ROOT, 'server/src');
const WEB = path.join(ROOT, 'webui/web/src');
/** Beyond this a file is split by subject. */
const MAX_LINES = 800;
const read = (...p: string[]) => readFileSync(path.join(...p), 'utf8');
const list = (d: string) => readdirSync(d, { withFileTypes: true });
const folders = [SERVER, WEB].flatMap((d) =>
  list(d)
    .filter((x) => x.isDirectory())
    .map((x) => path.join(d, x.name)),
);

/** What a component is made of, as its README writes it: "db/users.rs", "i18n/", "components/Login.tsx". A module split in files is told file by file, tests aside. */
const pieces = (d: string) =>
  list(d)
    .flatMap((x) => {
      if (x.name === 'README.md' || x.name === 'tests.rs') return [];
      if (!x.isDirectory()) return [x.name];
      const inside = list(path.join(d, x.name)).map((y) => y.name);
      return x.name === 'components' || inside.includes('mod.rs')
        ? inside.filter((y) => y !== 'tests.rs').map((y) => `${x.name}/${y}`)
        : [`${x.name}/`];
    })
    .sort();
const named = (readme: string) => [...readme.matchAll(/^\| `([^`]+)` \|/gm)].map((m) => m[1]!).sort();

describe('cartelle per componente', () => {
  it.each(folders.map((d) => [path.relative(ROOT, d), d]))(
    '%s: il README dice ogni file, in tutte e due le lingue',
    (_, d) => {
      const halves = read(d, 'README.md').split('\n---\n');
      expect(halves).toHaveLength(2);
      for (const h of halves) expect(named(h)).toEqual(pieces(d));
    },
  );
  it('niente file sciolti fuori dai componenti', () => {
    const loose = (d: string) =>
      list(d)
        .filter((x) => x.isFile())
        .map((x) => x.name)
        .sort();
    expect(loose(SERVER)).toEqual(['main.rs']);
    expect(loose(WEB)).toEqual(['App.tsx', 'main.tsx']);
  });
  it('i README principali rimandano a ogni componente', () => {
    for (const [f, d] of [
      ['server', SERVER],
      ['webui', WEB],
    ] as const) {
      const s = read(ROOT, f, 'README.md');
      for (const x of folders.filter((y) => path.dirname(y) === d))
        expect(s.split(`${path.relative(path.join(ROOT, f), x)}/README.md)`), x).toHaveLength(3);
    }
  });
  it('CLAUDE.md dice ogni cartella con quello che contiene, come il README', () => {
    const rules = read(ROOT, 'CLAUDE.md');
    for (const [f, d] of [
      ['server', SERVER],
      ['webui', WEB],
    ] as const) {
      const italian = read(ROOT, f, 'README.md').split('\n---\n')[1]!;
      for (const x of folders.filter((y) => path.dirname(y) === d)) {
        const row = italian.split('\n').find((l) => l.includes(`${path.relative(path.join(ROOT, f), x)}/README.md)`))!;
        expect(rules).toContain(`| \`${path.basename(x)}/\` | ${row.split(' | ').slice(1).join(' | ')}`);
      }
    }
  });
  it('main.rs trova ogni modulo, e nessuno resta fuori', () => {
    const declared = [...read(SERVER, 'main.rs').matchAll(/#\[path = "([^"]+)"\]\nmod (\w+);/g)];
    for (const [, f, name] of declared) {
      expect(existsSync(path.join(SERVER, f!)), f).toBe(true);
      expect([`${name}.rs`, 'mod.rs']).toContain(path.basename(f!));
    }
    const files = readdirSync(SERVER, { recursive: true, encoding: 'utf8' }).filter(
      (f) => f.endsWith('.rs') && f !== 'main.rs',
    );
    const split = files.filter((f) => f.endsWith('/mod.rs')).map((f) => path.dirname(f));
    expect(declared.map((m) => m[1]).sort()).toEqual(
      files.filter((f) => f.endsWith('/mod.rs') || !split.includes(path.dirname(f))).sort(),
    );
    // A split module declares its own pieces.
    for (const d of split) {
      const inner = [...read(SERVER, d, 'mod.rs').matchAll(/^(?:pub )?mod (\w+);/gm)].map((m) => `${d}/${m[1]}.rs`);
      expect(inner.sort(), d).toEqual(files.filter((f) => path.dirname(f) === d && !f.endsWith('/mod.rs')).sort());
    }
  });
  it('nessun file di codice così lungo da non potersi leggere', () => {
    const roots = [SERVER, path.join(ROOT, 'server/api-docs'), path.join(ROOT, 'webui/shared'), WEB];
    const long = roots.flatMap((r) =>
      readdirSync(r, { recursive: true, encoding: 'utf8' })
        .filter((f) => /\.(rs|tsx?|mjs|css)$/.test(f))
        .map((f) => [path.relative(ROOT, path.join(r, f)), read(r, f).split('\n').length - 1] as const)
        .filter(([, n]) => n > MAX_LINES),
    );
    expect(long).toEqual([]);
  });
  it('i file inclusi nel programma ci sono', () => {
    const rust = readdirSync(SERVER, { recursive: true, encoding: 'utf8' }).filter((f) => f.endsWith('.rs'));
    const included = rust.flatMap((f) =>
      [...read(SERVER, f).matchAll(/include_(?:str|bytes)!\("([^"]+)"\)/g)].map((m) =>
        path.join(SERVER, path.dirname(f), m[1]!),
      ),
    );
    expect(included.length).toBeGreaterThan(3);
    for (const f of included) expect(existsSync(f), f).toBe(true);
  });
});
