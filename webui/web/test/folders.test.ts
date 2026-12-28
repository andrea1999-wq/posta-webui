import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOT = path.join(import.meta.dirname, '../../..');
const SERVER = path.join(ROOT, 'server/src');
const WEB = path.join(ROOT, 'webui/web/src');
const read = (...p: string[]) => readFileSync(path.join(...p), 'utf8');
const list = (d: string) => readdirSync(d, { withFileTypes: true });
const folders = [SERVER, WEB].flatMap((d) => list(d).filter((x) => x.isDirectory()).map((x) => path.join(d, x.name)));

/** What a component is made of, as its README writes it: "db.rs", "imap/", "components/Login.tsx". */
const pieces = (d: string) => list(d).flatMap((x) => (x.name === 'README.md' ? [] : x.name === 'components' ? list(path.join(d, x.name)).map((y) => `components/${y.name}`) : [x.isDirectory() ? `${x.name}/` : x.name])).sort();
const named = (readme: string) => [...readme.matchAll(/^\| `([^`]+)` \|/gm)].map((m) => m[1]!).sort();

describe('cartelle per componente', () => {
  it.each(folders.map((d) => [path.relative(ROOT, d), d]))('%s: il README dice ogni file, in tutte e due le lingue', (_, d) => {
    const halves = read(d, 'README.md').split('\n---\n');
    expect(halves).toHaveLength(2);
    for (const h of halves) expect(named(h)).toEqual(pieces(d));
  });
  it('niente file sciolti fuori dai componenti', () => {
    const loose = (d: string) => list(d).filter((x) => x.isFile()).map((x) => x.name).sort();
    expect(loose(SERVER)).toEqual(['main.rs']);
    expect(loose(WEB)).toEqual(['App.tsx', 'main.tsx', 'styles.css']);
  });
  it('i README principali rimandano a ogni componente', () => {
    for (const [f, d] of [['server', SERVER], ['webui', WEB]] as const) {
      const s = read(ROOT, f, 'README.md');
      for (const x of folders.filter((y) => path.dirname(y) === d)) expect(s.split(`${path.relative(path.join(ROOT, f), x)}/README.md)`), x).toHaveLength(3);
    }
  });
  it('main.rs trova ogni modulo, e nessuno resta fuori', () => {
    const declared = [...read(SERVER, 'main.rs').matchAll(/#\[path = "([^"]+)"\]\nmod (\w+);/g)];
    for (const [, f, name] of declared) {
      expect(existsSync(path.join(SERVER, f!)), f).toBe(true);
      expect([`${name}.rs`, 'mod.rs']).toContain(path.basename(f!));
    }
    const files = folders.filter((d) => d.startsWith(SERVER)).flatMap((d) => list(d).filter((x) => x.name.endsWith('.rs')).map((x) => `${path.basename(d)}/${x.name}`));
    expect(declared.map((m) => m[1]).sort()).toEqual([...files, 'mail/imap/mod.rs'].sort());
  });
  it('i file inclusi nel programma ci sono', () => {
    const rust = readdirSync(SERVER, { recursive: true, encoding: 'utf8' }).filter((f) => f.endsWith('.rs'));
    const included = rust.flatMap((f) => [...read(SERVER, f).matchAll(/include_(?:str|bytes)!\("([^"]+)"\)/g)].map((m) => path.join(SERVER, path.dirname(f), m[1]!)));
    expect(included.length).toBeGreaterThan(3);
    for (const f of included) expect(existsSync(f), f).toBe(true);
  });
});
