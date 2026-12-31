import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';
import { listen, fake, fakeImap, fakeSmtp } from './fake-oauth.js';

/** Signing in to Gmail mailboxes on Google's site, against a fake Google. */
const gm = inject('greenmail');
const GINA = 'gina@gmail.com';
const ID = '123-abc.apps.googleusercontent.com';
const SECRET = 'segreto-dell-app';
const PERMISSIONS = 'openid https://mail.google.com/ https://www.googleapis.com/auth/userinfo.email';
const f = fake();
const requests: { where: string; q: Record<string, string> }[] = [];
let [scope, revoked, who, verified, renewal] = [PERMISSIONS, false, GINA, true, true];
/** As the server's manager downloads it from Google's console. */
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'posta-google-')), 'google.json');
let google: http.Server;
let ctx: Engine;
let cookie = '';
let ports = { imap: 0, smtp: 0 };

const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const begin = async (c = cookie) => {
  const { json } = await api(
    'POST',
    '/api/oauth/google/start',
    { color: '#112233', displayName: 'Gina', email: '' },
    c,
  );
  return { id: json.id as string, u: new URL(json.url) };
};
const callback = (q: Record<string, string>, headers: Record<string, string> = {}) =>
  ctx.inject({ method: 'GET', url: `/auth/google/ritorno?${new URLSearchParams(q)}`, headers });
const confirm = (q: Record<string, string>, headers: Record<string, string> = {}) =>
  ctx.inject({
    method: 'POST',
    url: '/auth/google/ritorno',
    headers: { 'content-type': 'application/x-www-form-urlencoded', ...headers },
    payload: new URLSearchParams(q).toString(),
  });
const state = async (id: string) => (await api('GET', `/api/oauth/google/start/${id}`)).json;
const mailboxes = async (c = cookie) => (await api('GET', '/api/accounts', undefined, c)).json as AccountView[];
const exchanges = () => requests.filter((x) => x.q.grant_type === 'authorization_code').length;

beforeAll(async () => {
  ports = { imap: await fakeImap(gm, f), smtp: await fakeSmtp(gm, f) };
  google = http.createServer((req, res) => {
    let b = '';
    req
      .on('data', (d) => (b += d))
      .on('end', () => {
        const q = Object.fromEntries(new URLSearchParams(b));
        const where = new URL(req.url!, 'http://x').pathname;
        requests.push({ where, q });
        const reply = (code: number, v: unknown) =>
          res.writeHead(code, { 'content-type': 'application/json' }).end(JSON.stringify(v));
        if (where === '/revoke') return reply(200, {});
        if (q.client_id !== ID || q.client_secret !== SECRET) return reply(401, { error: 'invalid_client' });
        if (q.grant_type === 'refresh_token')
          return revoked
            ? reply(400, { error: 'invalid_grant', error_description: 'Token has been expired or revoked.' })
            : reply(200, { access_token: f.good, expires_in: 3600 });
        const id = Buffer.from(JSON.stringify({ aud: ID, email: who, email_verified: verified })).toString('base64url');
        reply(200, {
          access_token: f.good,
          ...(renewal ? { refresh_token: `rinnovo-${requests.length}` } : {}),
          scope: scope,
          id_token: `x.${id}.y`,
        });
      });
  });
  await listen(google);
  fs.writeFileSync(file, JSON.stringify({ web: { client_id: ID, client_secret: SECRET, redirect_uris: [] } }));
  ctx = new Engine({
    POSTA_GOOGLE_FILE: file,
    POSTA_PROVA_GOOGLE: `http://127.0.0.1:${(google.address() as AddressInfo).port}/?imap=${ports.imap}&smtp=${ports.smtp}`,
  });
  await ctx.startUp();
  cookie = await ctx.enter('gina');
});
afterAll(async () => {
  await ctx.close();
  for (const s of [google, ...f.neighbours]) s.close();
  fs.rmSync(path.dirname(file), { recursive: true });
});

describe('accesso con Google', () => {
  let account: AccountView;
  it("l'accesso è acceso per tutti dal server: chi usa Posta non vede né imposta l'app", async () => {
    const me = (await api('GET', '/api/me')).json;
    expect(me.oauth).toEqual(['google']);
    expect(JSON.stringify(me)).not.toMatch(/segreto|googleusercontent/);
    for (const m of ['GET', 'PUT'])
      expect(
        (await ctx.inject({ method: m, url: '/api/oauth/google', headers: { cookie, 'x-posta': '1' } })).statusCode,
      ).toBe(404);
    expect((await api('POST', '/api/oauth/altro/start', { color: '#112233' })).status).toBe(404);
    expect((await api('POST', '/api/oauth/google/start', { color: '#112233' }, '')).status).toBe(401);
  });
  it('le pagine che Google chiede si vedono senza entrare', async () => {
    for (const [p, t] of [
      ['/informazioni', 'Posta non vede la password'],
      ['/privacy', 'Limited Use'],
      ['/condizioni', 'AGPL'],
    ]) {
      const r = await ctx.inject({ method: 'GET', url: p! });
      expect(r.statusCode).toBe(200);
      expect(r.body).toContain(t);
      expect(r.body).not.toMatch(/gina|<script/);
      expect(r.headers['content-security-policy']).toContain("default-src 'self'");
    }
  });
  it('collega la casella, anche dal browser aperto da una app', async () => {
    const { id, u } = await begin();
    expect(Object.fromEntries(u.searchParams)).toMatchObject({
      client_id: ID,
      access_type: 'offline',
      code_challenge_method: 'S256',
      scope: 'openid email https://mail.google.com/',
    });
    expect(u.toString()).not.toContain(SECRET);
    expect(await state(id)).toEqual({ state: 'wait' });
    // With a single user there's nobody to be confused with: no questions.
    const r = await callback({ state: id, code: 'codice', scope: PERMISSIONS });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain(GINA);
    expect(r.headers['referrer-policy']).toBe('no-referrer');
    const { q } = requests.findLast((x) => x.q.grant_type === 'authorization_code')!;
    expect(crypto.createHash('sha256').update(q.code_verifier!).digest('base64url')).toBe(
      u.searchParams.get('code_challenge'),
    );
    expect(await state(id)).toMatchObject({ state: 'done', warning: null });
    [account] = (await mailboxes()) as [AccountView];
    // Gmail puts sent messages in Sent by itself.
    expect(account).toMatchObject({ email: GINA, oauth: 'google', displayName: 'Gina', appendSent: false });
    expect(JSON.stringify(account)).not.toMatch(/rinnovo|gettone|segreto/);
    expect(new Set(f.signIns.map((a) => `${a.where} ${a.user} ${a.token}`))).toEqual(
      new Set([`imap ${GINA} ${f.good}`, `smtp ${GINA} ${f.good}`]),
    );
    // The same return isn't valid twice.
    expect((await callback({ state: id, code: 'codice' })).statusCode).toBe(400);
  });
  it('legge senza chiedere a Google un gettone ogni volta', async () => {
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: GINA, pass: 'x' },
      logger: false,
    });
    await c.connect();
    await c.append(
      'INBOX',
      Buffer.from(`From: b@example.com\r\nTo: ${GINA}\r\nSubject: Da Google\r\nMessage-ID: <g1@x>\r\n\r\nciao\r\n`),
    );
    await c.logout();
    const before = requests.length;
    expect(JSON.stringify((await api('GET', '/api/messages')).json)).toContain('Da Google');
    expect((await api('GET', '/api/folders')).status).toBe(200);
    expect(requests.length).toBe(before);
  });
  it('modificandola il gettone non può andare a un altro server', async () => {
    const unreachable = { host: '127.0.0.1', port: 1, tls: 'none', user: 'ladro' };
    const r = await api('PUT', `/api/accounts/${account.id}`, {
      ...account,
      name: 'Mia',
      imap: unreachable,
      smtp: unreachable,
      oauth: null,
    });
    expect(r.status).toBe(200);
    expect(r.json).toMatchObject({ name: 'Mia', email: GINA, oauth: 'google', imap: account.imap });
    const fake = await api('POST', '/api/accounts', {
      ...account,
      oauth: 'google',
      imap: { ...account.imap, password: 'x' },
      smtp: { ...account.smtp, password: 'x' },
    });
    expect(fake.status).toBe(502);
  });
  it('un gettone scaduto si rinnova da solo; se Google revoca lo dice, e ricollegando torna la stessa casella', async () => {
    f.good = 'gettone-2';
    await ctx.stop('SIGTERM');
    await ctx.startUp();
    expect((await api('GET', '/api/folders')).status).toBe(200);
    expect(f.signIns.at(-1)!.token).toBe('gettone-2');
    revoked = true;
    await ctx.stop('SIGTERM');
    await ctx.startUp();
    expect(JSON.stringify(await api('GET', '/api/folders'))).toContain('ricollegala');
    revoked = false;
    const { id } = await begin();
    expect((await callback({ state: id, code: 'c' })).statusCode).toBe(200);
    expect(await state(id)).toMatchObject({ state: 'done', accountId: account.id });
    expect(await mailboxes()).toHaveLength(1);
  });
  it('una casella con la password passa a Google e la password sparisce; una con lo stesso indirizzo altrove resta', async () => {
    const putsEvent = (id: string, email: string, port: number, n: number) =>
      ctx.write(`INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at)
        SELECT '${id}', user_id, 'Vecchia', 'Io', '${email}', '#445566', json_set(imap, '$.host', '${n ? 'imap.altrove.it' : '127.0.0.1'}', '$.port', ${port}, '$.user', '${email}'), x'0102', smtp, x'0102', 1, 5, 1 FROM accounts WHERE id = '${account.id}'`);
    await ctx.stop('SIGTERM');
    putsEvent('conpassword', 'anna@gmail.com', ports.imap, 0);
    putsEvent('altrove', 'luca@gmail.com', 993, 1);
    await ctx.startUp();
    for (const [email, id, howMany] of [
      ['anna@gmail.com', 'conpassword', 3],
      ['luca@gmail.com', null, 4],
    ] as const) {
      who = email;
      const g = await begin();
      expect((await callback({ state: g.id, code: 'c' })).statusCode).toBe(200);
      const s = await state(g.id);
      if (id) expect(s.accountId).toBe(id);
      const l = await mailboxes();
      expect(l).toHaveLength(howMany);
      expect(l.find((x) => x.id === s.accountId)).toMatchObject({
        email,
        oauth: 'google',
        appendSent: false,
        ...(id ? { name: 'Vecchia', color: '#445566' } : {}),
      });
    }
    expect(ctx.rows("SELECT hex(imap_password) h FROM accounts WHERE id = 'conpassword'")[0]!.h).not.toBe('0102');
    expect((await mailboxes()).find((x) => x.id === 'altrove')).toMatchObject({ oauth: null, name: 'Vecchia' });
    who = GINA;
  });
  it('togliendo la casella il permesso si chiude anche da Google', async () => {
    const anna = (await mailboxes()).find((x) => x.email === 'anna@gmail.com')!;
    expect((await api('DELETE', `/api/accounts/${anna.id}`)).status).toBe(200);
    const r = requests.filter((x) => x.where === '/revoke');
    expect(r).toHaveLength(1);
    expect(r[0]!.q.token).toMatch(/^rinnovo-/);
    expect(r[0]!.q).not.toHaveProperty('client_secret');
  });
  it('rifiuta stati inventati, permessi mancanti, indirizzi non verificati e annullamenti', async () => {
    expect((await callback({ state: 'inventato', code: 'x' })).statusCode).toBe(400);
    const attempt = async (change: () => void, text: string) => {
      change();
      const g = await begin();
      const r = await callback({ state: g.id, code: 'x' });
      expect(r.statusCode).toBe(400);
      expect((await state(g.id)).error).toContain(text);
      [scope, who, verified, renewal] = [PERMISSIONS, GINA, true, true];
    };
    await attempt(() => (scope = 'openid https://www.googleapis.com/auth/userinfo.email'), 'permesso');
    await attempt(() => (verified = false), 'di chi è la casella');
    await attempt(() => (who = 'senza-chiocciola'), 'di chi è la casella');
    await attempt(() => (renewal = false), 'duraturo');
    let g = await begin();
    expect((await callback({ state: g.id, error: '<script>alert(1)</script>' })).body).not.toContain('<script>');
    g = await begin();
    await callback({ state: g.id, error: 'access_denied' });
    expect((await state(g.id)).error).toContain('annullato');
    // One service's return isn't valid for the other.
    g = await begin();
    expect((await ctx.inject({ method: 'GET', url: `/auth/microsoft/ritorno?state=${g.id}&code=x` })).statusCode).toBe(
      400,
    );
    expect(await state(g.id)).toEqual({ state: 'wait' });
  });
  it('con più utenti nessuno si prende la casella di un altro con un collegamento mandato', async () => {
    const carlo = await ctx.enter('carlo');
    const howMany = (await mailboxes()).length;
    let g = await begin();
    expect((await api('GET', `/api/oauth/google/start/${g.id}`, undefined, carlo)).json.state).toBe('error');
    // Carlo opens Gina's link in the browser where Carlo is signed in: refused.
    let used = exchanges();
    expect(
      (await callback({ state: g.id, code: 'x' }, { cookie: carlo, 'sec-fetch-site': 'cross-site' })).statusCode,
    ).toBe(400);
    expect(exchanges()).toBe(used);
    // In a browser without sign-in we first ask whose Posta this is, without using the code.
    g = await begin();
    const code = '4/0"><script>alert(1)</script>';
    const r = await callback({ state: g.id, code: code });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain('<b>gina</b>');
    expect(r.body).not.toContain('<script>');
    expect(r.headers['x-frame-options']).toBe('DENY');
    expect(exchanges()).toBe(used);
    expect(await state(g.id)).toEqual({ state: 'wait' });
    // Another site can't confirm in the user's place.
    for (const s of ['cross-site', 'same-site'])
      expect((await confirm({ state: g.id, code: code }, { 'sec-fetch-site': s })).statusCode).toBe(403);
    expect(exchanges()).toBe(used);
    expect((await confirm({ state: g.id, code: code }, { 'sec-fetch-site': 'same-origin' })).statusCode).toBe(200);
    expect(requests.at(-1)!.q.code ?? requests.findLast((x) => x.q.code)!.q.code).toBe(code);
    expect((await confirm({ state: g.id, code: code })).statusCode).toBe(400);
    // Whoever is signed in in the same browser doesn't have to confirm anything.
    g = await begin();
    used = exchanges();
    expect((await callback({ state: g.id, code: 'x' }, { cookie, 'sec-fetch-site': 'cross-site' })).body).toContain(
      'è in Posta',
    );
    expect(exchanges()).toBe(used + 1);
    expect(await mailboxes()).toHaveLength(howMany);
    expect(await mailboxes(carlo)).toEqual([]);
  });
  it('nel registro del server non finiscono gettoni, codici o segreti', () => {
    expect(ctx.journal).not.toMatch(/rinnovo-\d|gettone-\d|segreto-dell-app|codice/);
  });
});
