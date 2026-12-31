import http from 'node:http';
import type { AddressInfo } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { Engine } from './engine.js';

/** A newer version of the server: asked to GitHub, told only to whoever manages it. */
let ctx: Engine;
let owner = '';
let other = '';
let release: unknown = { tag_name: 'v99.1.0', body: '- New\n\n---\n\n- Nuovo' };
const requests: http.IncomingHttpHeaders[] = [];
const github = http.createServer((req, res) => {
  requests.push(req.headers);
  res.writeHead(release ? 200 : 503, { 'content-type': 'application/json' }).end(JSON.stringify(release));
});
const api = async (method: string, url: string, body?: unknown, cookie = owner) => {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
beforeAll(async () => {
  await new Promise<void>((ok) => github.listen(0, '127.0.0.1', ok));
  ctx = new Engine({ POSTA_PROVA_VERSIONI: `http://127.0.0.1:${(github.address() as AddressInfo).port}/` });
  await ctx.startUp();
  owner = await ctx.enter('capo');
  other = await ctx.enter('altro');
});
afterAll(async () => {
  await ctx.close();
  github.close();
});

describe('versione nuova del server', () => {
  it('la vede solo chi gestisce', async () => {
    for (const [m, u, b] of [
      ['GET', '/api/server/version', undefined],
      ['PUT', '/api/server/version', { check: false }],
      ['POST', '/api/server/version/check', undefined],
    ] as const) {
      expect((await api(m, u, b, other)).status, m).toBe(403);
      expect((await api(m, u, b, '')).status, m).toBe(401);
    }
    expect((await api('GET', '/api/server/version')).json).toMatchObject({
      check: true,
      checkedAt: null,
      newer: null,
      notes: '',
    });
    expect(requests).toHaveLength(0);
  });
  it('se GitHub non risponde lo dice, e si può riprovare', async () => {
    const good = release;
    release = null;
    expect((await api('POST', '/api/server/version/check')).status).toBeGreaterThanOrEqual(500);
    release = good;
    const { json, status } = await api('POST', '/api/server/version/check');
    expect(status).toBe(200);
    expect(json).toMatchObject({
      newer: '99.1.0',
      notes: '- New\n\n---\n\n- Nuovo',
      checkedAt: expect.stringMatching(/Z$/),
    });
    // Nothing about this server goes out: no version, no address.
    for (const h of requests) expect(h['user-agent']).toBe('posta');
    expect(JSON.stringify(requests)).not.toContain(json.version);
  });
  it('non chiede due volte di fila, e spento non dice più nulla', async () => {
    const n = requests.length;
    await api('POST', '/api/server/version/check');
    expect(requests).toHaveLength(n);
    expect((await api('PUT', '/api/server/version', { check: false })).json).toMatchObject({
      check: false,
      newer: null,
      notes: '',
    });
    expect((await api('PUT', '/api/server/version', { check: true })).json).toMatchObject({
      check: true,
      newer: '99.1.0',
    });
  });
});
