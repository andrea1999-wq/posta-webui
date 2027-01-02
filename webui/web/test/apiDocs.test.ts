import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { files, openapi } from '../../../server/api-docs/build.mjs';
import { canTry, checked, docLang } from '../src/apiDocs/rules';

const ROOT = path.join(import.meta.dirname, '../../..');
const SRC = path.join(ROOT, 'server/src');
const read = (f: string) => readFileSync(path.join(ROOT, f), 'utf8');

/** Routes written in the server's code: "get /api/me". */
function routes(): string[] {
  const out: string[] = [];
  for (const f of readdirSync(SRC, { recursive: true, encoding: 'utf8' }).filter((x) => x.endsWith('.rs'))) {
    const s = readFileSync(path.join(SRC, f), 'utf8').split('#[cfg(test)]')[0]!;
    for (const m of s.matchAll(/\.route\(\s*(?:&format!\()?"([^"]+)"/g)) {
      // Only the methods at the first level: what is inside the parentheses is the handler.
      let depth = 1;
      let level = '';
      for (let i = m.index + '.route('.length; depth && i < s.length; i++) {
        if (s[i] === ')') depth--;
        if (depth === 1) level += s[i];
        if (s[i] === '(') depth++;
      }
      const address = m[1] === '/auth/{}/ritorno' ? '/auth/{provider}/ritorno' : m[1]!;
      for (const [, method] of level.matchAll(/(?:^|[\s.,])(get|post|put|delete|patch|any)(?=[(.)]|$)/g))
        out.push(`${method} ${address}`);
    }
  }
  return out.sort();
}
type Doc = { paths: Record<string, Record<string, any>>; components: { schemas: Record<string, unknown> } };
const it_ = openapi('it') as unknown as Doc;
const en = openapi('en') as unknown as Doc;
const operations = (d: Doc) =>
  Object.entries(d.paths).flatMap(([p, l]) =>
    Object.entries(l).map(([m, op]) => ({ name: `${m} ${p}`, path: p, method: m, op })),
  );

describe('documentazione delle API', () => {
  it('ci sono tutte le rotte del server, e nessuna inventata', () => {
    const real = routes();
    expect(real.length).toBeGreaterThan(110);
    expect(
      operations(it_)
        .map((x) => x.name)
        .sort(),
    ).toEqual(real);
  });
  it('i file generati sono quelli di adesso: node server/api-docs/build.mjs', () => {
    for (const [f, s] of Object.entries(files() as Record<string, string>)) expect(read(f) === s, f).toBe(true);
  });
  it('il server trova dove scrivere la sua versione', () => {
    for (const l of ['it', 'en'])
      expect(read(`server/src/http/openapi/${l}.json`).split('"version": "latest"')).toHaveLength(2);
    expect(read('server/src/http/api/preferences.rs')).toContain(String.raw`"\"version\": \"latest\""`);
  });
  it('ogni rimando porta a una forma che esiste, e ogni forma serve', () => {
    const used = new Set([...JSON.stringify(it_).matchAll(/#\/components\/schemas\/(\w+)/g)].map((m) => m[1]));
    expect([...used].sort()).toEqual(Object.keys(it_.components.schemas).sort());
  });
  it('ogni chiamata è spiegata, con i parametri del suo indirizzo e un nome solo suo', () => {
    const l = operations(it_);
    expect(new Set(l.map((x) => x.op.operationId)).size).toBe(l.length);
    for (const { name, path: p, op } of l) {
      expect(op.summary?.length, name).toBeGreaterThan(3);
      const wanted = [...p.matchAll(/\{(\w+)\}/g)].map((m) => m[1]);
      expect(
        (op.parameters ?? []).filter((x: any) => x.in === 'path').map((x: any) => x.name),
        name,
      ).toEqual(wanted);
    }
  });
  it('le due lingue hanno la stessa struttura', () => {
    const shape = (x: unknown): unknown =>
      Array.isArray(x)
        ? x.map(shape)
        : x && typeof x === 'object'
          ? Object.fromEntries(Object.entries(x).map(([k, v]) => [k, shape(v)]))
          : typeof x;
    expect(shape(en)).toEqual(shape(it_));
    expect(en).not.toEqual(it_);
  });
  it('chi cambia qualcosa deve mandare x-posta', () => {
    const without = operations(it_)
      .filter((x) => x.method !== 'get' && !(x.op.parameters ?? []).some((p: any) => p.$ref?.endsWith('/XPosta')))
      .map((x) => x.name);
    expect(without.sort()).toEqual([
      'post /auth/{provider}/ritorno',
      'post /mcp',
      'post /oauth/register',
      'post /oauth/token',
    ]);
  });
});

describe('la pagina della documentazione', () => {
  it('prova solo ciò che legge', () => {
    const allowed = operations(it_).filter((x) => canTry(it_, x.path, x.method));
    expect(allowed.length).toBeGreaterThan(30);
    expect(allowed.every((x) => x.method === 'get')).toBe(true);
    for (const p of ['/api/ws', '/api/notifications', '/i/{name}', '/auth/dev-login', '/auth/{provider}/ritorno'])
      expect(canTry(it_, p, 'get'), p).toBe(false);
    expect(canTry(it_, '/api/send', 'post')).toBe(false);
    expect(canTry(it_, '/api/spam', 'delete')).toBe(false);
    expect(canTry(it_, '/api/niente', 'get')).toBe(false);
  });
  it('niente parte se non è una lettura da questo server', () => {
    const here = 'https://posta.example.com';
    expect(checked({ url: '/api/me' }, here, 'en').url).toBe('/api/me');
    expect(checked({ url: `${here}/api/me`, method: 'GET', headers: { a: '1' } }, here, 'en')).toMatchObject({
      headers: { a: '1', 'x-lingua': 'en' },
    });
    for (const r of [
      { url: '/api/send', method: 'POST' },
      { url: '/api/spam', method: 'delete' },
      { url: 'https://altro.example.com/api/me', method: 'GET' },
    ])
      expect(() => checked(r, here, 'it')).toThrow();
  });
  it('in tedesco si legge in inglese, e la lingua scelta vince', () => {
    expect([
      docLang(null, 'it'),
      docLang(null, 'en'),
      docLang(null, 'de'),
      docLang('en', 'it'),
      docLang('it', 'de'),
      docLang('xx', 'it'),
    ]).toEqual(['it', 'en', 'en', 'en', 'it', 'en']);
  });
});
