import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { describe, expect, it } from 'vitest';

const source = fs.readFileSync(path.resolve(import.meta.dirname, '../public/sw.js'), 'utf8');
const ORIGIN = 'https://mail.example.com';

/** sw.js with a cache in memory and a server that answers what `net` says. */
function worker(net: (path: string) => Response | null, on = true) {
  const listeners = new Map<string, (e: unknown) => void>();
  const stores = new Map<string, Map<string, Response>>();
  const pathOf = (k: string | Request) => {
    const u = new URL(typeof k === 'string' ? k : k.url, ORIGIN);
    return u.pathname + u.search;
  };
  const caches = {
    has: async (n: string) => stores.has(n),
    open: async (n: string) => {
      const m = stores.get(n) ?? stores.set(n, new Map()).get(n)!;
      return {
        match: async (k: string) => m.get(pathOf(k))?.clone(),
        put: async (k: string, r: Response) => void m.set(pathOf(k), r),
      };
    },
  };
  if (on)
    stores.set('posta-files', new Map()).set(
      'posta-app',
      new Map([
        ['/', new Response('kept page')],
        ['/assets/a.js', new Response('kept script')],
      ]),
    );
  const self = {
    location: { origin: ORIGIN },
    navigator: { language: 'it' },
    clients: { matchAll: async () => [] },
    addEventListener: (t: string, f: (e: unknown) => void) => listeners.set(t, f),
  };
  const fetch = async (r: { url: string }) => {
    const a = net(pathOf(r.url));
    if (!a) throw new TypeError('Failed to fetch');
    return a;
  };
  vm.runInNewContext(source, { self, caches, fetch, URL, Response, Headers, Promise, Date, setTimeout });
  /** What the page gets, or `null` if the service worker stays out of it. */
  const ask = async (url: string, mode = 'cors') => {
    let answer: Promise<Response> | null = null;
    const after: Promise<unknown>[] = [];
    listeners.get('fetch')!({
      request: { method: 'GET', url: ORIGIN + url, mode },
      respondWith: (p: Promise<Response>) => (answer = p),
      waitUntil: (p: Promise<unknown>) => after.push(p),
    });
    if (!answer) return null;
    const r = await (answer as Promise<Response>);
    await Promise.all(after);
    return r;
  };
  return { ask, stores };
}
const FILE = '/api/attachment?accountId=a&folder=INBOX&uid=1&uidValidity=1&index=0';
const pdf = () =>
  new Response('%PDF', {
    headers: { 'content-type': 'application/pdf', 'content-disposition': 'attachment; filename=a.pdf' },
  });

describe('service worker without the server', () => {
  it('keeps an attachment that was opened, and gives it back when the server is gone', async () => {
    let up = true;
    const { ask, stores } = worker(() => (up ? pdf() : null));
    expect(await (await ask(`${FILE}&view=pdf`))!.text()).toBe('%PDF');
    const copy = stores.get('posta-files')!.get(FILE)!;
    expect([copy.headers.get('x-kept-size'), Number(copy.headers.get('x-kept-at')) > 0]).toEqual(['4', true]);
    up = false;
    expect(await (await ask(FILE))!.text()).toBe('%PDF');
    expect((await ask(`${FILE}&view=pdf`))!.headers.get('content-disposition')).toBe('inline');
    await expect(ask(FILE.replace('uid=1', 'uid=2'))).rejects.toThrow();
  });
  it('keeps nothing when the choice is off, nor an error', async () => {
    const off = worker(pdf, false);
    await off.ask(FILE);
    expect(off.stores.size).toBe(0);
    const bad = worker(() => new Response('no', { status: 404 }));
    expect((await bad.ask(FILE))!.status).toBe(404);
    expect(bad.stores.get('posta-files')!.size).toBe(0);
  });
  it('opens the page from the copy, and stays out of the API and the public pages', async () => {
    const { ask } = worker((p) => (p === '/' ? new Response('', { status: 502 }) : null));
    expect(await (await ask('/', 'navigate'))!.text()).toBe('kept page');
    expect(await (await ask('/calendar', 'navigate'))!.text()).toBe('kept page');
    expect(await (await ask('/assets/a.js'))!.text()).toBe('kept script');
    for (const p of ['/api/me', '/auth/logout', '/privacy', '/api-docs/'])
      expect(await ask(p, 'navigate'), p).toBeNull();
  });
});
