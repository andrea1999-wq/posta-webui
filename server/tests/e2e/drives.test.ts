import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import type { Drives } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';
import { ascolta } from './fake-oauth.js';

/** Files too big for a message, on a fake Google Drive and a fake OneDrive. */
const GINA = 'gina@example.com';
const GOOGLE = '123-abc.apps.googleusercontent.com';
const MICROSOFT = '11111111-2222-3333-4444-555555555555';
const AMBITO = { google: 'https://www.googleapis.com/auth/drive.file', microsoft: 'https://graph.microsoft.com/Files.ReadWrite' };
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'posta-drive-')), 'google.json');
type Chi = 'google' | 'microsoft';
let servizio: http.Server;
let base = '';
let ctx: Motore;
let cookie = '';
let rinnovi = 0;
let ambito: string | null = null;
let guasto: { dove: RegExp; codice: number; corpo?: string } | null = null;
/** The connection drops halfway: only these bytes of the next piece are kept. */
let soloPrimi: number | null = null;
/** The next piece arrives, but its answer gets lost. */
let risposta = true;
const chieste: { metodo: string; dove: string; auth?: string; corpo: Buffer; q: URLSearchParams; testate: http.IncomingHttpHeaders }[] = [];
let ricevuto = Buffer.alloc(0);
const cancellati: string[] = [];

const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const bin = Buffer.isBuffer(body);
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': bin ? 'application/octet-stream' : 'application/json' } : {}) }, payload: body === undefined ? undefined : bin ? body : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const depositi = async (c = cookie) => (await api('GET', '/api/drives', undefined, c)).json as Drives;
async function collega(chi: Chi, c = cookie) {
  const { json } = await api('POST', `/api/oauth/${chi}/start`, { files: true, email: GINA }, c);
  const u = new URL(json.url);
  const r = await ctx.inject({ method: 'GET', url: `/auth/${chi}/ritorno?${new URLSearchParams({ state: json.id, code: 'codice' })}`, headers: { cookie: c } });
  return { u, r, stato: (await api('GET', `/api/oauth/${chi}/start/${json.id}`, undefined, c)).json };
}
const comincia = (driveId: string, name: string, size: number, c = cookie) => api('POST', '/api/uploads', { driveId, name, type: 'video/mp4', size }, c);

beforeAll(async () => {
  servizio = http.createServer((req, res) => {
    const pezzi: Buffer[] = [];
    req.on('data', (d) => pezzi.push(d)).on('end', () => {
      const corpo = Buffer.concat(pezzi);
      const u = new URL(req.url!, 'http://x');
      const dove = u.pathname;
      const ms = dove.startsWith('/v1.0') || dove === '/ms-carico';
      chieste.push({ metodo: req.method!, dove, auth: req.headers.authorization, corpo, q: u.searchParams, testate: req.headers });
      const json = (codice: number, v?: unknown, h = {}) => res.writeHead(codice, { 'content-type': 'application/json', ...h }).end(v === undefined ? '' : JSON.stringify(v));
      if (dove === '/revoke') return json(200, {});
      if (dove === '/token') {
        const q = Object.fromEntries(new URLSearchParams(corpo.toString()));
        const chi: Chi = q.client_id === MICROSOFT ? 'microsoft' : 'google';
        const id = Buffer.from(JSON.stringify({ aud: q.client_id, email: GINA, email_verified: true, preferred_username: GINA })).toString('base64url');
        // Microsoft changes the refresh token at every use.
        return json(200, { access_token: `gettone-${chi}`, refresh_token: chi === 'microsoft' || q.code ? `rinnovo-${++rinnovi}` : undefined, expires_in: 3600, scope: ambito ?? AMBITO[chi], id_token: `x.${id}.y` });
      }
      if (guasto?.dove.test(dove)) return res.writeHead(guasto.codice).end(guasto.corpo ?? '{}');
      const carico = dove === '/g-carico' || dove === '/ms-carico';
      if (carico ? req.headers.authorization : req.headers.authorization !== `Bearer gettone-${ms ? 'microsoft' : 'google'}`) return json(401);
      if (dove === '/upload/drive/v3/files') return json(200, undefined, { location: `${base}g-carico` });
      if (dove.endsWith(':/createUploadSession')) return json(200, { uploadUrl: `${base}ms-carico` });
      if (carico && req.method === 'DELETE') return res.writeHead(204).end();
      if (carico && (req.method === 'GET' || req.headers['content-range']?.startsWith('bytes */'))) return ms ? json(200, { nextExpectedRanges: [`${ricevuto.length}-`] }) : json(308, undefined, ricevuto.length ? { range: `bytes=0-${ricevuto.length - 1}` } : {});
      if (carico) {
        const [, da, a, tot] = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(req.headers['content-range']!)!.map(Number);
        if (da !== ricevuto.length || a! - da! + 1 !== corpo.length) return json(416);
        ricevuto = Buffer.concat([ricevuto, corpo.subarray(0, soloPrimi ?? corpo.length)]);
        soloPrimi = null;
        if (!risposta) {
          risposta = true;
          return void req.socket.destroy();
        }
        if (ricevuto.length < tot!) return ms ? json(202, { nextExpectedRanges: [`${ricevuto.length}-`] }) : json(308, undefined, { range: `bytes=0-${ricevuto.length - 1}` });
        return json(ms ? 201 : 200, { id: 'file!1', webViewLink: 'https://drive.example.com/file/1/view' });
      }
      if (dove === '/drive/v3/about') return json(200, { kind: 'drive#about' });
      if (dove === '/drive/v3/files/file!1/permissions') return json(200, { id: 'anyoneWithLink' });
      if (dove === '/v1.0/me/drive/items/file!1/createLink') return json(201, { link: { webUrl: 'https://1drv.example.com/x' } });
      if (req.method === 'DELETE') return void (cancellati.push(dove), res.writeHead(204).end());
      json(404);
    });
  });
  await ascolta(servizio);
  base = `http://127.0.0.1:${(servizio.address() as AddressInfo).port}/`;
  fs.writeFileSync(file, JSON.stringify({ web: { client_id: GOOGLE, client_secret: 'segreto-dell-app' } }));
  ctx = new Motore({ POSTA_GOOGLE_FILE: file, POSTA_PROVA_GOOGLE: base, POSTA_MICROSOFT_ID: MICROSOFT, POSTA_PROVA_MICROSOFT: base });
  await ctx.avvia();
  cookie = await ctx.entra('gina');
});
afterAll(async () => {
  await ctx?.close();
  servizio.close();
  fs.rmSync(path.dirname(file), { recursive: true });
});
beforeEach(() => {
  [ricevuto, guasto, soloPrimi, ambito] = [Buffer.alloc(0), null, null, null];
  chieste.length = cancellati.length = 0;
});

describe('file grandi su Drive e OneDrive', () => {
  const id: Record<Chi, string> = { google: '', microsoft: '' };
  it('si collegano con un permesso loro, solo per i file', async () => {
    expect(await depositi()).toEqual({ drives: [], available: ['google', 'microsoft'] });
    for (const chi of ['google', 'microsoft'] as const) {
      const { u, r, stato } = await collega(chi);
      expect(u.searchParams.get('scope')).toBe(chi === 'google' ? `openid email ${AMBITO.google}` : `openid email profile offline_access ${AMBITO.microsoft}`);
      expect(r.statusCode, r.body).toBe(200);
      expect(r.body).toContain(chi === 'google' ? 'Google Drive di' : 'OneDrive di');
      expect(stato).toMatchObject({ state: 'done' });
    }
    const d = await depositi();
    expect(d.drives.map((x) => [x.kind, x.email])).toEqual([['google', GINA], ['microsoft', GINA]]);
    expect(JSON.stringify(d)).not.toMatch(/rinnovo|gettone/);
    // Not a mailbox, and unreadable in the database.
    expect((await api('GET', '/api/accounts')).json).toEqual([]);
    expect(ctx.righe('SELECT token FROM drives').map((r) => Buffer.from(Object.values(r as object)[0] as Uint8Array).toString('latin1')).join()).not.toContain('rinnovo');
    for (const x of d.drives) id[x.kind] = x.id;
    // Again with the same account: it doesn't double.
    await collega('google');
    expect((await depositi()).drives).toHaveLength(2);
  });
  it('senza la spunta sul permesso non si collega', async () => {
    ambito = 'openid email';
    expect((await collega('google')).stato).toMatchObject({ state: 'error', error: expect.stringContaining('permesso di caricare file') });
  });
  for (const chi of ['google', 'microsoft'] as const)
    it(`${chi}: il file arriva a pezzi, intero, e si ottiene un link di sola lettura`, async () => {
      const PEZZO = 10_485_760;
      const dati = Buffer.alloc(PEZZO + 5000, 'posta!');
      const { json: c } = await comincia(id[chi], 'Film: estate?.mp4', dati.length);
      expect(c.chunk).toBe(PEZZO);
      if (chi === 'google') expect(chieste.at(-1)).toMatchObject({ dove: '/upload/drive/v3/files', testate: { 'x-upload-content-length': String(dati.length), 'x-upload-content-type': 'video/mp4' } });
      else expect(decodeURIComponent(chieste.at(-1)!.dove)).toBe('/v1.0/me/drive/root:/Posta/Film_ estate_.mp4:/createUploadSession');
      const primo = await api('PUT', `/api/uploads/${c.id}?from=0`, dati.subarray(0, PEZZO));
      expect(primo).toEqual({ status: 200, json: { next: PEZZO } });
      // Sent twice, as after a dropped connection: nothing doubles.
      expect((await api('PUT', `/api/uploads/${c.id}?from=0`, dati.subarray(0, PEZZO))).json).toEqual({ next: PEZZO });
      const fine = (await api('PUT', `/api/uploads/${c.id}?from=${PEZZO}`, dati.subarray(PEZZO))).json;
      expect(fine).toEqual({ next: dati.length, url: chi === 'google' ? 'https://drive.example.com/file/1/view' : 'https://1drv.example.com/x' });
      expect(ricevuto.equals(dati)).toBe(true);
      const permesso = chieste.find((x) => /permissions|createLink/.test(x.dove))!;
      expect(JSON.parse(permesso.corpo.toString())).toEqual(chi === 'google' ? { role: 'reader', type: 'anyone' } : { type: 'view', scope: 'anonymous' });
      // Changed one's mind: the file goes away from there too.
      expect((await api('DELETE', `/api/uploads/${c.id}`)).status).toBe(200);
      expect(cancellati).toEqual([chi === 'google' ? '/drive/v3/files/file!1' : '/v1.0/me/drive/items/file!1']);
    });
  it('se ne arriva solo una parte si riprende da lì', async () => {
    const dati = Buffer.alloc(9000, 'abc');
    const { json: c } = await comincia(id.google, 'a.bin', dati.length);
    soloPrimi = 4000;
    expect((await api('PUT', `/api/uploads/${c.id}?from=0`, dati)).json).toEqual({ next: 4000 });
    expect((await api('PUT', `/api/uploads/${c.id}?from=4000`, dati.subarray(4000))).json.url).toContain('https://');
    expect(ricevuto.equals(dati)).toBe(true);
  });
  for (const chi of ['google', 'microsoft'] as const)
    it(`${chi}: se la risposta si perde si chiede quanto è arrivato, senza rimandare`, async () => {
      const PEZZO = 10_485_760;
      const dati = Buffer.alloc(PEZZO + 100, 'xyz');
      const { json: c } = await comincia(id[chi], 'b.bin', dati.length);
      risposta = false;
      expect((await api('PUT', `/api/uploads/${c.id}?from=0`, dati.subarray(0, PEZZO))).status).toBe(503);
      expect((await api('PUT', `/api/uploads/${c.id}?from=0`, dati.subarray(0, PEZZO))).json).toEqual({ next: PEZZO });
      expect((await api('PUT', `/api/uploads/${c.id}?from=${PEZZO}`, dati.subarray(PEZZO))).json.url).toContain('https://');
      expect(ricevuto.equals(dati)).toBe(true);
    });
  it('gli errori si capiscono, e un file senza link non resta lì', async () => {
    guasto = { dove: /upload\/drive/, codice: 403, corpo: '{"error":{"errors":[{"reason":"accessNotConfigured"}]}}' };
    expect((await comincia(id.google, 'a.bin', 10)).json.error).toContain('Google Drive API');
    guasto = { dove: /upload\/drive/, codice: 403, corpo: 'storageQuotaExceeded' };
    expect((await comincia(id.google, 'a.bin', 10)).json.error).toContain('più spazio');
    guasto = { dove: /createLink/, codice: 403 };
    const { json: c } = await comincia(id.microsoft, 'a.bin', 10);
    const r = await api('PUT', `/api/uploads/${c.id}?from=0`, Buffer.alloc(10));
    expect(r.status).toBe(502);
    expect(r.json.error).toContain('link pubblici');
    expect(cancellati).toEqual(['/v1.0/me/drive/items/file!1']);
  });
  it('dice se l’API di Drive è accesa, spenta o se non si può sapere', async () => {
    const stato = async (c = cookie) => (await api('GET', '/api/drives/check', undefined, c)).json;
    expect(await stato()).toEqual({ google: 'ok' });
    guasto = { dove: /about/, codice: 403, corpo: '{"error":{"errors":[{"reason":"accessNotConfigured"}]}}' };
    expect(await stato()).toEqual({ google: 'off' });
    guasto = { dove: /about/, codice: 500 };
    expect(await stato()).toEqual({ google: 'unknown' });
    expect(await stato(await ctx.entra('ada'))).toEqual({ google: 'missing' });
  });
  it('un altro utente non vede né usa niente di tutto questo', async () => {
    const altro = await ctx.entra('ugo');
    expect((await depositi(altro)).drives).toEqual([]);
    expect((await comincia(id.google, 'a.bin', 10, altro)).status).toBe(404);
    const { json: c } = await comincia(id.google, 'a.bin', 10);
    expect((await api('PUT', `/api/uploads/${c.id}?from=0`, Buffer.alloc(10), altro)).status).toBe(404);
    expect((await api('DELETE', `/api/uploads/${c.id}`, undefined, altro)).status).toBe(404);
    expect((await api('DELETE', `/api/drives/${id.google}`, undefined, altro)).status).toBe(404);
    for (const [m, u] of [['GET', '/api/drives'], ['POST', '/api/uploads'], ['PUT', `/api/uploads/${c.id}?from=0`]] as const) expect((await api(m, u, m === 'GET' ? undefined : {}, '')).status).toBe(401);
  });
  it('scollegando, il permesso si chiude', async () => {
    expect((await api('DELETE', `/api/drives/${id.google}`)).json.drives).toHaveLength(1);
    expect(chieste.filter((x) => x.dove === '/revoke')).toHaveLength(1);
    expect((await comincia(id.google, 'a.bin', 10)).status).toBe(404);
  });
});
