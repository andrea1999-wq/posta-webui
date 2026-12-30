import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { Motore } from './engine.js';

/** The description of the API: only for who is signed in, in their language, with the version that is running. */
let ctx: Motore;
let cookie = '';
const leggi = async (query = '', h: Record<string, string> = {}) => {
  const r = await ctx.inject({ method: 'GET', url: `/api/openapi.json${query}`, headers: { cookie, ...h } });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
beforeAll(async () => {
  ctx = new Motore();
  await ctx.avvia();
  cookie = await ctx.entra('dora');
});
afterAll(() => ctx?.close());

describe('documentazione delle API', () => {
  it('serve l’accesso', async () => {
    expect((await leggi('', { cookie: '' })).status).toBe(401);
  });
  it('nella lingua chiesta, il tedesco in inglese', async () => {
    const titolo = async (q: string, h = {}) => (await leggi(q, h)).json.info.title;
    expect(await titolo('')).toBe('API di Posta');
    expect(await titolo('?lang=en')).toBe('Posta API');
    expect(await titolo('', { 'x-lingua': 'de' })).toBe('Posta API');
    expect(await titolo('?lang=it', { 'x-lingua': 'en' })).toBe('API di Posta');
  });
  it('dice la versione del server che gira', async () => {
    const { status, json } = await leggi();
    expect(status).toBe(200);
    expect(json.info.version).toMatch(/^\d+\.\d+\.\d+$/);
    expect(json.info.version).toBe((await leggi('?lang=en')).json.info.version);
  });
  it('le chiamate senza parametri che si possono provare rispondono come descritto', async () => {
    const { json } = await leggi();
    const chiuse = ['/api/server/version', '/api/server/oauth', '/api/users', '/api/office', '/api/office/clicks', '/api/office/replies', '/api/office/away'];
    for (const [url, l] of Object.entries<any>(json.paths)) {
      const op = l.get;
      if (!op?.['x-posta-try'] || url.includes('{') || (op.parameters ?? []).some((p: { required?: boolean }) => p.required)) continue;
      const r = await ctx.inject({ method: 'GET', url, headers: { cookie } });
      expect([200, ...(chiuse.includes(url) ? [403] : [])], url).toContain(r.statusCode);
      const schema = op.responses[200].content['application/json']?.schema;
      if (r.statusCode !== 200 || !schema) continue;
      const nome = schema.$ref?.split('/').pop();
      const forma = nome ? json.components.schemas[nome] : schema;
      const v = JSON.parse(r.body);
      if (forma.type === 'array') expect(Array.isArray(v), url).toBe(true);
      else for (const k of forma.required ?? []) expect(v, url).toHaveProperty(k);
    }
  });
});
