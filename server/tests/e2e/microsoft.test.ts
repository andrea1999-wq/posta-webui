import crypto from 'node:crypto';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';
import { listen, fake, fakeImap, fakeSmtp } from './fake-oauth.js';

/** Signing in to Microsoft mailboxes on their site, against a fake Microsoft. */
const gm = inject('greenmail');
const GINA = 'gina@contoso.com';
const ID = '11111111-2222-3333-4444-555555555555';
const PERMISSIONS = 'https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send';
const PERSONAL = '9188040d-6c67-4c5b-b112-36a304b66dad';
let ctx: Engine;
let cookie = '';
const requests: Record<string, string>[] = [];
const f = fake();
const { signIns } = f;
let scope = PERMISSIONS;
let revoked = false;
let org = 'una-azienda';
let who = GINA;
let microsoft: http.Server;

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
    '/api/oauth/microsoft/start',
    { color: '#112233', displayName: 'Gina', email: '' },
    c,
  );
  return { id: json.id as string, u: new URL(json.url) };
};
/** Without cookies: it's the system browser opened by the apps. */
const callback = (q: Record<string, string>, headers: Record<string, string> = {}) =>
  ctx.inject({ method: 'GET', url: `/auth/microsoft/ritorno?${new URLSearchParams(q)}`, headers });
const state = async (id: string) => (await api('GET', `/api/oauth/microsoft/start/${id}`)).json;

beforeAll(async () => {
  const [i, s] = [await fakeImap(gm, f), await fakeSmtp(gm, f)];
  microsoft = http.createServer((req, res) => {
    let b = '';
    req
      .on('data', (d) => (b += d))
      .on('end', () => {
        const q = Object.fromEntries(new URLSearchParams(b));
        requests.push(q);
        const reply = (code: number, v: unknown) =>
          res.writeHead(code, { 'content-type': 'application/json' }).end(JSON.stringify(v));
        if (q.client_id !== ID)
          return reply(400, { error: 'unauthorized_client', error_description: 'AADSTS700016: x' });
        if (q.grant_type === 'refresh_token')
          return revoked
            ? reply(400, { error: 'invalid_grant', error_description: 'AADSTS700082: scaduto' })
            : reply(200, { access_token: f.good, refresh_token: `rinnovo-${requests.length}`, expires_in: 3600 });
        const id = Buffer.from(JSON.stringify({ aud: ID, preferred_username: who, tid: org })).toString('base64url');
        reply(200, {
          access_token: f.good,
          refresh_token: `rinnovo-${requests.length}`,
          scope: scope,
          id_token: `x.${id}.y`,
        });
      });
  });
  await listen(microsoft);
  ctx = new Engine({
    POSTA_MICROSOFT_ID: ID,
    POSTA_PROVA_MICROSOFT: `http://127.0.0.1:${(microsoft.address() as AddressInfo).port}/?imap=${i}&smtp=${s}`,
  });
  await ctx.startUp();
  cookie = await ctx.enter('gina');
});
afterAll(async () => {
  await ctx.close();
  for (const s of [microsoft, ...f.neighbours]) s.close();
});

describe('accesso con Microsoft', () => {
  let account: AccountView;
  it("l'accesso è acceso per tutti dal server, senza niente da impostare", async () => {
    expect((await api('GET', '/api/me')).json.oauth).toEqual(['microsoft']);
    expect(JSON.stringify((await api('GET', '/api/me')).json)).not.toContain(ID);
    const r = await api('POST', '/api/oauth/google/start', { color: '#112233' });
    expect([r.status, r.json.error]).toEqual([502, expect.stringContaining('non è acceso')]);
  });
  it('collega la casella anche da un browser senza accesso a Posta', async () => {
    const { id, u } = await begin();
    expect(u.searchParams.get('scope')).toContain(PERMISSIONS);
    expect(u.searchParams.get('scope')).toContain('offline_access');
    expect(await state(id)).toEqual({ state: 'wait' });
    const r = await callback({ state: u.searchParams.get('state')!, code: 'codice' });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain(GINA);
    const q = requests.findLast((x) => x.grant_type === 'authorization_code')!;
    expect(crypto.createHash('sha256').update(q.code_verifier!).digest('base64url')).toBe(
      u.searchParams.get('code_challenge'),
    );
    expect(q).not.toHaveProperty('client_secret');
    expect(await state(id)).toMatchObject({ state: 'done', warning: null });
    [account] = (await api('GET', '/api/accounts')).json as [AccountView];
    // Exchange doesn't copy to Sent by itself.
    expect(account).toMatchObject({ email: GINA, oauth: 'microsoft', displayName: 'Gina', appendSent: true });
    expect(JSON.stringify(account)).not.toMatch(/rinnovo|gettone/);
    expect(new Set(signIns.map((a) => `${a.where} ${a.user} ${a.token}`))).toEqual(
      new Set([`imap ${GINA} ${f.good}`, `smtp ${GINA} ${f.good}`]),
    );
    // The same return isn't valid twice.
    expect((await callback({ state: u.searchParams.get('state')!, code: 'codice' })).statusCode).toBe(400);
  });
  it('una copia dei dati con questa casella è buona, anche se il comando non sa nulla di Microsoft', () => {
    const copy = path.join(ctx.data, 'copia-oauth.db');
    expect(ctx.command(['copia', copy]).code).toBe(0);
    const r = ctx.command(['verifica', copy]);
    expect(r.text).toMatch(/La copia è buona.*1 casella/);
    expect(r.code).toBe(0);
  });
  it('legge senza chiedere a Microsoft un gettone ogni volta', async () => {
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
      Buffer.from(`From: b@example.com\r\nTo: ${GINA}\r\nSubject: Da Exchange\r\nMessage-ID: <g1@x>\r\n\r\nciao\r\n`),
    );
    await c.logout();
    const before = requests.length;
    expect(JSON.stringify((await api('GET', '/api/messages')).json)).toContain('Da Exchange');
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
    expect(r.json).toMatchObject({ name: 'Mia', email: GINA, oauth: 'microsoft', imap: account.imap });
    const fake = await api('POST', '/api/accounts', {
      ...account,
      oauth: 'microsoft',
      imap: { ...account.imap, password: 'x' },
      smtp: { ...account.smtp, password: 'x' },
    });
    expect(fake.status).toBe(502);
  });
  it('salva il gettone di rinnovo nuovo a ogni uso', async () => {
    f.good = 'gettone-2';
    for (let i = 0; i < 2; i++) {
      await ctx.stop('SIGTERM');
      await ctx.startUp();
      const used = requests.length;
      expect((await api('GET', '/api/folders')).status).toBe(200);
      expect(signIns.at(-1)!.token).toBe('gettone-2');
      const q = requests[used]!;
      expect(q.grant_type).toBe('refresh_token');
      // The second time it uses the one received the first time, not the initial one.
      if (i) expect(q.refresh_token).toBe(`rinnovo-${used}`);
    }
  });
  it('se Microsoft revoca lo dice, e ricollegando torna la stessa casella', async () => {
    revoked = true;
    await ctx.stop('SIGTERM');
    await ctx.startUp();
    expect(JSON.stringify(await api('GET', '/api/folders'))).toContain('ricollegala');
    revoked = false;
    const { id, u } = await begin();
    expect((await callback({ state: u.searchParams.get('state')!, code: 'c' })).statusCode).toBe(200);
    expect(await state(id)).toMatchObject({ state: 'done', accountId: account.id });
    expect((await api('GET', '/api/accounts')).json).toHaveLength(1);
  });
  it("con l'invio spento dall'azienda la casella si legge lo stesso, e lo dice", async () => {
    f.smtpDown = true;
    who = 'anna@outlook.com';
    org = PERSONAL;
    const { id } = await begin();
    const r = await callback({ state: id, code: 'c' });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain('solo leggere');
    const s = await state(id);
    expect(s.warning).toContain('Authenticated SMTP');
    const a = ((await api('GET', '/api/accounts')).json as AccountView[]).find((x) => x.id === s.accountId)!;
    expect(a).toMatchObject({ email: 'anna@outlook.com', appendSent: false });
    expect((await api('PUT', `/api/accounts/${a.id}`, { ...a, name: 'Personale' })).status).toBe(200);
    expect((await api('DELETE', `/api/accounts/${a.id}`)).status).toBe(200);
    [f.smtpDown, who, org] = [false, GINA, 'una-azienda'];
  });
  it('rifiuta stati inventati, permessi mancanti, annullamenti e altri utenti', async () => {
    expect((await callback({ state: 'inventato', code: 'x' })).statusCode).toBe(400);
    scope = 'openid email';
    let g = await begin();
    expect((await callback({ state: g.id, code: 'x' })).body).toContain('permesso');
    scope = PERMISSIONS;
    g = await begin();
    const r = await callback({
      state: g.id,
      error: '<script>alert(1)</script>',
      error_description: '<script>alert(2)</script>',
    });
    expect(r.body).not.toContain('<script>');
    g = await begin();
    await callback({ state: g.id, error: 'access_denied' });
    expect((await state(g.id)).error).toContain('annullato');
    g = await begin();
    await callback({
      state: g.id,
      error: 'access_denied',
      error_description: 'AADSTS90094: Admin consent is required',
    });
    expect((await state(g.id)).error).toContain('amministratore');
    const other = await ctx.enter('carlo');
    g = await begin();
    expect((await api('GET', `/api/oauth/microsoft/start/${g.id}`, undefined, other)).json.state).toBe('error');
    expect((await callback({ state: g.id, code: 'x' }, { cookie: other })).statusCode).toBe(400);
    expect((await api('GET', '/api/accounts', undefined, other)).json).toEqual([]);
    // With two users, without sign-in in this browser we first ask whose Posta this is.
    g = await begin();
    expect((await callback({ state: g.id, code: 'x' })).body).toContain('<b>gina</b>');
    who = 'senza-chiocciola';
    g = await begin();
    expect((await callback({ state: g.id, code: 'x' }, { cookie })).statusCode).toBe(400);
    who = GINA;
  });
});
