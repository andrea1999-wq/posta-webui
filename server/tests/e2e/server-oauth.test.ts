import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { Engine } from './engine.js';

/** Google and Microsoft apps set from the settings by the server's manager, without touching its configuration. */
const G = '123-abc.apps.googleusercontent.com';
const M = 'AAAAAAAA-2222-3333-4444-555555555555';
let ctx: Engine;
let first = '';
let other = '';
const api = async (method: string, url: string, body?: unknown, c = first) => {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, body: r.body, json: JSON.parse(r.body) };
};
beforeAll(async () => {
  ctx = new Engine({});
  await ctx.startUp();
  first = await ctx.enter('primo');
  other = await ctx.enter('altro');
});
afterAll(() => ctx.close());

describe('accessi di Google e Microsoft dalle impostazioni', () => {
  it('li vede e li cambia solo il primo utente', async () => {
    expect((await api('GET', '/api/me')).json).toMatchObject({ manager: true, oauth: [] });
    expect((await api('GET', '/api/me', undefined, other)).json.manager).toBe(false);
    for (const [m, u, b] of [
      ['GET', '/api/server/oauth', undefined],
      ['PUT', '/api/server/oauth/microsoft', { clientId: M }],
      ['DELETE', '/api/server/oauth/microsoft', undefined],
    ] as const) {
      expect((await api(m, u, b, other)).status, m).toBe(403);
      expect((await api(m, u, b, '')).status, m).toBe(401);
    }
  });
  it('si accendono subito, senza riavviare, e il segreto non torna indietro', async () => {
    expect((await api('PUT', '/api/server/oauth/google', { clientId: G })).status).toBe(400);
    expect((await api('PUT', '/api/server/oauth/microsoft', { clientId: 'non-un-id' })).status).toBe(400);
    expect((await api('PUT', '/api/server/oauth/altro', { clientId: M })).status).toBe(404);
    await api('PUT', '/api/server/oauth/google', { clientId: G, secret: 'GOCSPX-segreto' });
    const r = await api('PUT', '/api/server/oauth/microsoft', { clientId: ` ${M} ` });
    expect(r.json).toEqual([
      { provider: 'google', clientId: G, fixed: false, redirect: expect.stringMatching(/\/auth\/google\/ritorno$/) },
      {
        provider: 'microsoft',
        clientId: M.toLowerCase(),
        fixed: false,
        redirect: expect.stringMatching(/\/auth\/microsoft\/ritorno$/),
      },
    ]);
    expect(r.body).not.toContain('GOCSPX');
    expect((await api('GET', '/api/me', undefined, other)).json.oauth).toEqual(['google', 'microsoft']);
    const { url } = (await api('POST', '/api/oauth/microsoft/start', { color: '#112233' }, other)).json;
    expect(new URL(url).searchParams.get('client_id')).toBe(M.toLowerCase());
  });
  it('si spengono', async () => {
    expect((await api('DELETE', '/api/server/oauth/google')).status).toBe(200);
    expect((await api('GET', '/api/me')).json.oauth).toEqual(['microsoft']);
  });
});
