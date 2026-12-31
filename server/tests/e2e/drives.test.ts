import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import type { Drives } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';
import { listen } from './fake-oauth.js';

/** Files too big for a message, on a fake Google Drive and a fake OneDrive. */
const GINA = 'gina@example.com';
const GOOGLE = '123-abc.apps.googleusercontent.com';
const MICROSOFT = '11111111-2222-3333-4444-555555555555';
const SCOPE = {
  google: 'https://www.googleapis.com/auth/drive.file',
  microsoft: 'https://graph.microsoft.com/Files.ReadWrite',
};
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'posta-drive-')), 'google.json');
type Caller = 'google' | 'microsoft';
let service: http.Server;
let base = '';
let ctx: Engine;
let cookie = '';
let renewals = 0;
let scope: string | null = null;
let broken: { where: RegExp; code: number; body?: string } | null = null;
/** The connection drops halfway: only these bytes of the next piece are kept. */
let firstOnly: number | null = null;
/** The next piece arrives, but its answer gets lost. */
let answer = true;
const requests: {
  method: string;
  where: string;
  auth?: string;
  body: Buffer;
  q: URLSearchParams;
  headlines: http.IncomingHttpHeaders;
}[] = [];
let received = Buffer.alloc(0);
const erased: string[] = [];

const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const bin = Buffer.isBuffer(body);
  const r = await ctx.inject({
    method,
    url,
    headers: {
      cookie: c,
      'x-posta': '1',
      ...(body !== undefined ? { 'content-type': bin ? 'application/octet-stream' : 'application/json' } : {}),
    },
    payload: body === undefined ? undefined : bin ? body : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const storages = async (c = cookie) => (await api('GET', '/api/drives', undefined, c)).json as Drives;
async function connect(who: Caller, c = cookie) {
  const { json } = await api('POST', `/api/oauth/${who}/start`, { files: true, email: GINA }, c);
  const u = new URL(json.url);
  const r = await ctx.inject({
    method: 'GET',
    url: `/auth/${who}/ritorno?${new URLSearchParams({ state: json.id, code: 'codice' })}`,
    headers: { cookie: c },
  });
  return { u, r, state: (await api('GET', `/api/oauth/${who}/start/${json.id}`, undefined, c)).json };
}
const begin = (driveId: string, name: string, size: number, c = cookie) =>
  api('POST', '/api/uploads', { driveId, name, type: 'video/mp4', size }, c);

beforeAll(async () => {
  service = http.createServer((req, res) => {
    const pieces: Buffer[] = [];
    req
      .on('data', (d) => pieces.push(d))
      .on('end', () => {
        const body = Buffer.concat(pieces);
        const u = new URL(req.url!, 'http://x');
        const where = u.pathname;
        const ms = where.startsWith('/v1.0') || where === '/ms-carico';
        requests.push({
          method: req.method!,
          where,
          auth: req.headers.authorization,
          body,
          q: u.searchParams,
          headlines: req.headers,
        });
        const json = (code: number, v?: unknown, h = {}) =>
          res
            .writeHead(code, { 'content-type': 'application/json', ...h })
            .end(v === undefined ? '' : JSON.stringify(v));
        if (where === '/revoke') return json(200, {});
        if (where === '/token') {
          const q = Object.fromEntries(new URLSearchParams(body.toString()));
          const who: Caller = q.client_id === MICROSOFT ? 'microsoft' : 'google';
          const id = Buffer.from(
            JSON.stringify({ aud: q.client_id, email: GINA, email_verified: true, preferred_username: GINA }),
          ).toString('base64url');
          // Microsoft changes the refresh token at every use.
          return json(200, {
            access_token: `gettone-${who}`,
            refresh_token: who === 'microsoft' || q.code ? `rinnovo-${++renewals}` : undefined,
            expires_in: 3600,
            scope: scope ?? SCOPE[who],
            id_token: `x.${id}.y`,
          });
        }
        if (broken?.where.test(where)) return res.writeHead(broken.code).end(broken.body ?? '{}');
        const isUpload = where === '/g-carico' || where === '/ms-carico';
        if (
          isUpload
            ? req.headers.authorization
            : req.headers.authorization !== `Bearer gettone-${ms ? 'microsoft' : 'google'}`
        )
          return json(401);
        if (where === '/upload/drive/v3/files') return json(200, undefined, { location: `${base}g-carico` });
        if (where.endsWith(':/createUploadSession')) return json(200, { uploadUrl: `${base}ms-carico` });
        if (isUpload && req.method === 'DELETE') return res.writeHead(204).end();
        if (isUpload && (req.method === 'GET' || req.headers['content-range']?.startsWith('bytes */')))
          return ms
            ? json(200, { nextExpectedRanges: [`${received.length}-`] })
            : json(308, undefined, received.length ? { range: `bytes=0-${received.length - 1}` } : {});
        if (isUpload) {
          const [, from, a, tot] = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(req.headers['content-range']!)!.map(Number);
          if (from !== received.length || a! - from! + 1 !== body.length) return json(416);
          received = Buffer.concat([received, body.subarray(0, firstOnly ?? body.length)]);
          firstOnly = null;
          if (!answer) {
            answer = true;
            return void req.socket.destroy();
          }
          if (received.length < tot!)
            return ms
              ? json(202, { nextExpectedRanges: [`${received.length}-`] })
              : json(308, undefined, { range: `bytes=0-${received.length - 1}` });
          return json(ms ? 201 : 200, { id: 'file!1', webViewLink: 'https://drive.example.com/file/1/view' });
        }
        if (where === '/drive/v3/about') return json(200, { kind: 'drive#about' });
        if (where === '/drive/v3/files/file!1/permissions') return json(200, { id: 'anyoneWithLink' });
        if (where === '/v1.0/me/drive/items/file!1/createLink')
          return json(201, { link: { webUrl: 'https://1drv.example.com/x' } });
        if (req.method === 'DELETE') return void (erased.push(where), res.writeHead(204).end());
        json(404);
      });
  });
  await listen(service);
  base = `http://127.0.0.1:${(service.address() as AddressInfo).port}/`;
  fs.writeFileSync(file, JSON.stringify({ web: { client_id: GOOGLE, client_secret: 'segreto-dell-app' } }));
  ctx = new Engine({
    POSTA_GOOGLE_FILE: file,
    POSTA_PROVA_GOOGLE: base,
    POSTA_MICROSOFT_ID: MICROSOFT,
    POSTA_PROVA_MICROSOFT: base,
  });
  await ctx.startUp();
  cookie = await ctx.enter('gina');
});
afterAll(async () => {
  await ctx?.close();
  service.close();
  fs.rmSync(path.dirname(file), { recursive: true });
});
beforeEach(() => {
  [received, broken, firstOnly, scope] = [Buffer.alloc(0), null, null, null];
  requests.length = erased.length = 0;
});

describe('file grandi su Drive e OneDrive', () => {
  const id: Record<Caller, string> = { google: '', microsoft: '' };
  it('si collegano con un permesso loro, solo per i file', async () => {
    expect(await storages()).toEqual({ drives: [], available: ['google', 'microsoft'] });
    for (const who of ['google', 'microsoft'] as const) {
      const { u, r, state } = await connect(who);
      expect(u.searchParams.get('scope')).toBe(
        who === 'google' ? `openid email ${SCOPE.google}` : `openid email profile offline_access ${SCOPE.microsoft}`,
      );
      expect(r.statusCode, r.body).toBe(200);
      expect(r.body).toContain(who === 'google' ? 'Google Drive di' : 'OneDrive di');
      expect(state).toMatchObject({ state: 'done' });
    }
    const d = await storages();
    expect(d.drives.map((x) => [x.kind, x.email])).toEqual([
      ['google', GINA],
      ['microsoft', GINA],
    ]);
    expect(JSON.stringify(d)).not.toMatch(/rinnovo|gettone/);
    // Not a mailbox, and unreadable in the database.
    expect((await api('GET', '/api/accounts')).json).toEqual([]);
    expect(
      ctx
        .rows('SELECT token FROM drives')
        .map((r) => Buffer.from(Object.values(r as object)[0] as Uint8Array).toString('latin1'))
        .join(),
    ).not.toContain('rinnovo');
    for (const x of d.drives) id[x.kind] = x.id;
    // Again with the same account: it doesn't double.
    await connect('google');
    expect((await storages()).drives).toHaveLength(2);
  });
  it('senza la spunta sul permesso non si collega', async () => {
    scope = 'openid email';
    expect((await connect('google')).state).toMatchObject({
      state: 'error',
      error: expect.stringContaining('permesso di caricare file'),
    });
  });
  for (const who of ['google', 'microsoft'] as const)
    it(`${who}: il file arriva a pezzi, intero, e si ottiene un link di sola lettura`, async () => {
      const PIECE = 10_485_760;
      const data = Buffer.alloc(PIECE + 5000, 'posta!');
      const { json: c } = await begin(id[who], 'Film: estate?.mp4', data.length);
      expect(c.chunk).toBe(PIECE);
      if (who === 'google')
        expect(requests.at(-1)).toMatchObject({
          where: '/upload/drive/v3/files',
          headlines: { 'x-upload-content-length': String(data.length), 'x-upload-content-type': 'video/mp4' },
        });
      else
        expect(decodeURIComponent(requests.at(-1)!.where)).toBe(
          '/v1.0/me/drive/root:/Posta/Film_ estate_.mp4:/createUploadSession',
        );
      const first = await api('PUT', `/api/uploads/${c.id}?from=0`, data.subarray(0, PIECE));
      expect(first).toEqual({ status: 200, json: { next: PIECE } });
      // Sent twice, as after a dropped connection: nothing doubles.
      expect((await api('PUT', `/api/uploads/${c.id}?from=0`, data.subarray(0, PIECE))).json).toEqual({ next: PIECE });
      const end = (await api('PUT', `/api/uploads/${c.id}?from=${PIECE}`, data.subarray(PIECE))).json;
      expect(end).toEqual({
        next: data.length,
        url: who === 'google' ? 'https://drive.example.com/file/1/view' : 'https://1drv.example.com/x',
      });
      expect(received.equals(data)).toBe(true);
      const permission = requests.find((x) => /permissions|createLink/.test(x.where))!;
      expect(JSON.parse(permission.body.toString())).toEqual(
        who === 'google' ? { role: 'reader', type: 'anyone' } : { type: 'view', scope: 'anonymous' },
      );
      // Changed one's mind: the file goes away from there too.
      expect((await api('DELETE', `/api/uploads/${c.id}`)).status).toBe(200);
      expect(erased).toEqual([who === 'google' ? '/drive/v3/files/file!1' : '/v1.0/me/drive/items/file!1']);
    });
  it('se ne arriva solo una parte si riprende da lì', async () => {
    const data = Buffer.alloc(9000, 'abc');
    const { json: c } = await begin(id.google, 'a.bin', data.length);
    firstOnly = 4000;
    expect((await api('PUT', `/api/uploads/${c.id}?from=0`, data)).json).toEqual({ next: 4000 });
    expect((await api('PUT', `/api/uploads/${c.id}?from=4000`, data.subarray(4000))).json.url).toContain('https://');
    expect(received.equals(data)).toBe(true);
  });
  for (const who of ['google', 'microsoft'] as const)
    it(`${who}: se la risposta si perde si chiede quanto è arrivato, senza rimandare`, async () => {
      const PIECE = 10_485_760;
      const data = Buffer.alloc(PIECE + 100, 'xyz');
      const { json: c } = await begin(id[who], 'b.bin', data.length);
      answer = false;
      expect((await api('PUT', `/api/uploads/${c.id}?from=0`, data.subarray(0, PIECE))).status).toBe(503);
      expect((await api('PUT', `/api/uploads/${c.id}?from=0`, data.subarray(0, PIECE))).json).toEqual({ next: PIECE });
      expect((await api('PUT', `/api/uploads/${c.id}?from=${PIECE}`, data.subarray(PIECE))).json.url).toContain(
        'https://',
      );
      expect(received.equals(data)).toBe(true);
    });
  it('gli errori si capiscono, e un file senza link non resta lì', async () => {
    broken = { where: /upload\/drive/, code: 403, body: '{"error":{"errors":[{"reason":"accessNotConfigured"}]}}' };
    expect((await begin(id.google, 'a.bin', 10)).json.error).toContain('Google Drive API');
    broken = { where: /upload\/drive/, code: 403, body: 'storageQuotaExceeded' };
    expect((await begin(id.google, 'a.bin', 10)).json.error).toContain('più spazio');
    broken = { where: /createLink/, code: 403 };
    const { json: c } = await begin(id.microsoft, 'a.bin', 10);
    const r = await api('PUT', `/api/uploads/${c.id}?from=0`, Buffer.alloc(10));
    expect(r.status).toBe(502);
    expect(r.json.error).toContain('link pubblici');
    expect(erased).toEqual(['/v1.0/me/drive/items/file!1']);
  });
  it('dice se l’API di Drive è accesa, spenta o se non si può sapere', async () => {
    const state = async (c = cookie) => (await api('GET', '/api/drives/check', undefined, c)).json;
    expect(await state()).toEqual({ google: 'ok' });
    broken = { where: /about/, code: 403, body: '{"error":{"errors":[{"reason":"accessNotConfigured"}]}}' };
    expect(await state()).toEqual({ google: 'off' });
    broken = { where: /about/, code: 500 };
    expect(await state()).toEqual({ google: 'unknown' });
    expect(await state(await ctx.enter('ada'))).toEqual({ google: 'missing' });
  });
  it('un altro utente non vede né usa niente di tutto questo', async () => {
    const other = await ctx.enter('ugo');
    expect((await storages(other)).drives).toEqual([]);
    expect((await begin(id.google, 'a.bin', 10, other)).status).toBe(404);
    const { json: c } = await begin(id.google, 'a.bin', 10);
    expect((await api('PUT', `/api/uploads/${c.id}?from=0`, Buffer.alloc(10), other)).status).toBe(404);
    expect((await api('DELETE', `/api/uploads/${c.id}`, undefined, other)).status).toBe(404);
    expect((await api('DELETE', `/api/drives/${id.google}`, undefined, other)).status).toBe(404);
    for (const [m, u] of [
      ['GET', '/api/drives'],
      ['POST', '/api/uploads'],
      ['PUT', `/api/uploads/${c.id}?from=0`],
    ] as const)
      expect((await api(m, u, m === 'GET' ? undefined : {}, '')).status).toBe(401);
  });
  it('scollegando, il permesso si chiude', async () => {
    expect((await api('DELETE', `/api/drives/${id.google}`)).json.drives).toHaveLength(1);
    expect(requests.filter((x) => x.where === '/revoke')).toHaveLength(1);
    expect((await begin(id.google, 'a.bin', 10)).status).toBe(404);
  });
});
