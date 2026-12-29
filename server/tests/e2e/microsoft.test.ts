import crypto from 'node:crypto';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';
import { ascolta, finto, imapFinto, smtpFinto } from './fake-oauth.js';

/** Signing in to Microsoft mailboxes on their site, against a fake Microsoft. */
const gm = inject('greenmail');
const GINA = 'gina@contoso.com';
const ID = '11111111-2222-3333-4444-555555555555';
const PERMESSI = 'https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send';
const PERSONALI = '9188040d-6c67-4c5b-b112-36a304b66dad';
let ctx: Motore;
let cookie = '';
const chieste: Record<string, string>[] = [];
const f = finto();
const { accessi } = f;
let ambito = PERMESSI;
let revocato = false;
let org = 'una-azienda';
let chi = GINA;
let microsoft: http.Server;

const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const comincia = async (c = cookie) => {
  const { json } = await api('POST', '/api/oauth/microsoft/start', { color: '#112233', displayName: 'Gina', email: '' }, c);
  return { id: json.id as string, u: new URL(json.url) };
};
/** Without cookies: it's the system browser opened by the apps. */
const torna = (q: Record<string, string>, headers: Record<string, string> = {}) => ctx.inject({ method: 'GET', url: `/auth/microsoft/ritorno?${new URLSearchParams(q)}`, headers });
const stato = async (id: string) => (await api('GET', `/api/oauth/microsoft/start/${id}`)).json;

beforeAll(async () => {
  const [i, s] = [await imapFinto(gm, f), await smtpFinto(gm, f)];
  microsoft = http.createServer((req, res) => {
    let b = '';
    req.on('data', (d) => (b += d)).on('end', () => {
      const q = Object.fromEntries(new URLSearchParams(b));
      chieste.push(q);
      const di = (codice: number, v: unknown) => res.writeHead(codice, { 'content-type': 'application/json' }).end(JSON.stringify(v));
      if (q.client_id !== ID) return di(400, { error: 'unauthorized_client', error_description: 'AADSTS700016: x' });
      if (q.grant_type === 'refresh_token') return revocato ? di(400, { error: 'invalid_grant', error_description: 'AADSTS700082: scaduto' }) : di(200, { access_token: f.buono, refresh_token: `rinnovo-${chieste.length}`, expires_in: 3600 });
      const id = Buffer.from(JSON.stringify({ aud: ID, preferred_username: chi, tid: org })).toString('base64url');
      di(200, { access_token: f.buono, refresh_token: `rinnovo-${chieste.length}`, scope: ambito, id_token: `x.${id}.y` });
    });
  });
  await ascolta(microsoft);
  ctx = new Motore({ POSTA_MICROSOFT_ID: ID, POSTA_PROVA_MICROSOFT: `http://127.0.0.1:${(microsoft.address() as AddressInfo).port}/?imap=${i}&smtp=${s}` });
  await ctx.avvia();
  cookie = await ctx.entra('gina');
});
afterAll(async () => {
  await ctx.close();
  for (const s of [microsoft, ...f.vicini]) s.close();
});

describe('accesso con Microsoft', () => {
  let conto: AccountView;
  it("l'accesso è acceso per tutti dal server, senza niente da impostare", async () => {
    expect((await api('GET', '/api/me')).json.oauth).toEqual(['microsoft']);
    expect(JSON.stringify((await api('GET', '/api/me')).json)).not.toContain(ID);
    const r = await api('POST', '/api/oauth/google/start', { color: '#112233' });
    expect([r.status, r.json.error]).toEqual([502, expect.stringContaining('non è acceso')]);
  });
  it('collega la casella anche da un browser senza accesso a Posta', async () => {
    const { id, u } = await comincia();
    expect(u.searchParams.get('scope')).toContain(PERMESSI);
    expect(u.searchParams.get('scope')).toContain('offline_access');
    expect(await stato(id)).toEqual({ state: 'wait' });
    const r = await torna({ state: u.searchParams.get('state')!, code: 'codice' });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain(GINA);
    const q = chieste.findLast((x) => x.grant_type === 'authorization_code')!;
    expect(crypto.createHash('sha256').update(q.code_verifier!).digest('base64url')).toBe(u.searchParams.get('code_challenge'));
    expect(q).not.toHaveProperty('client_secret');
    expect(await stato(id)).toMatchObject({ state: 'done', warning: null });
    [conto] = (await api('GET', '/api/accounts')).json as [AccountView];
    // Exchange doesn't copy to Sent by itself.
    expect(conto).toMatchObject({ email: GINA, oauth: 'microsoft', displayName: 'Gina', appendSent: true });
    expect(JSON.stringify(conto)).not.toMatch(/rinnovo|gettone/);
    expect(new Set(accessi.map((a) => `${a.dove} ${a.user} ${a.token}`))).toEqual(new Set([`imap ${GINA} ${f.buono}`, `smtp ${GINA} ${f.buono}`]));
    // The same return isn't valid twice.
    expect((await torna({ state: u.searchParams.get('state')!, code: 'codice' })).statusCode).toBe(400);
  });
  it('una copia dei dati con questa casella è buona, anche se il comando non sa nulla di Microsoft', () => {
    const copia = path.join(ctx.dati, 'copia-oauth.db');
    expect(ctx.comando(['copia', copia]).codice).toBe(0);
    const r = ctx.comando(['verifica', copia]);
    expect(r.testo).toMatch(/La copia è buona.*1 casella/);
    expect(r.codice).toBe(0);
  });
  it('legge senza chiedere a Microsoft un gettone ogni volta', async () => {
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: GINA, pass: 'x' }, logger: false });
    await c.connect();
    await c.append('INBOX', Buffer.from(`From: b@example.com\r\nTo: ${GINA}\r\nSubject: Da Exchange\r\nMessage-ID: <g1@x>\r\n\r\nciao\r\n`));
    await c.logout();
    const prima = chieste.length;
    expect(JSON.stringify((await api('GET', '/api/messages')).json)).toContain('Da Exchange');
    expect((await api('GET', '/api/folders')).status).toBe(200);
    expect(chieste.length).toBe(prima);
  });
  it('modificandola il gettone non può andare a un altro server', async () => {
    const via = { host: '127.0.0.1', port: 1, tls: 'none', user: 'ladro' };
    const r = await api('PUT', `/api/accounts/${conto.id}`, { ...conto, name: 'Mia', imap: via, smtp: via, oauth: null });
    expect(r.status).toBe(200);
    expect(r.json).toMatchObject({ name: 'Mia', email: GINA, oauth: 'microsoft', imap: conto.imap });
    const finta = await api('POST', '/api/accounts', { ...conto, oauth: 'microsoft', imap: { ...conto.imap, password: 'x' }, smtp: { ...conto.smtp, password: 'x' } });
    expect(finta.status).toBe(502);
  });
  it('salva il gettone di rinnovo nuovo a ogni uso', async () => {
    f.buono = 'gettone-2';
    for (let i = 0; i < 2; i++) {
      await ctx.ferma('SIGTERM');
      await ctx.avvia();
      const usati = chieste.length;
      expect((await api('GET', '/api/folders')).status).toBe(200);
      expect(accessi.at(-1)!.token).toBe('gettone-2');
      const q = chieste[usati]!;
      expect(q.grant_type).toBe('refresh_token');
      // The second time it uses the one received the first time, not the initial one.
      if (i) expect(q.refresh_token).toBe(`rinnovo-${usati}`);
    }
  });
  it('se Microsoft revoca lo dice, e ricollegando torna la stessa casella', async () => {
    revocato = true;
    await ctx.ferma('SIGTERM');
    await ctx.avvia();
    expect(JSON.stringify(await api('GET', '/api/folders'))).toContain('ricollegala');
    revocato = false;
    const { id, u } = await comincia();
    expect((await torna({ state: u.searchParams.get('state')!, code: 'c' })).statusCode).toBe(200);
    expect(await stato(id)).toMatchObject({ state: 'done', accountId: conto.id });
    expect((await api('GET', '/api/accounts')).json).toHaveLength(1);
  });
  it("con l'invio spento dall'azienda la casella si legge lo stesso, e lo dice", async () => {
    f.smtpSpento = true;
    chi = 'anna@outlook.com';
    org = PERSONALI;
    const { id } = await comincia();
    const r = await torna({ state: id, code: 'c' });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain('solo leggere');
    const s = await stato(id);
    expect(s.warning).toContain('Authenticated SMTP');
    const a = ((await api('GET', '/api/accounts')).json as AccountView[]).find((x) => x.id === s.accountId)!;
    expect(a).toMatchObject({ email: 'anna@outlook.com', appendSent: false });
    expect((await api('PUT', `/api/accounts/${a.id}`, { ...a, name: 'Personale' })).status).toBe(200);
    expect((await api('DELETE', `/api/accounts/${a.id}`)).status).toBe(200);
    [f.smtpSpento, chi, org] = [false, GINA, 'una-azienda'];
  });
  it('rifiuta stati inventati, permessi mancanti, annullamenti e altri utenti', async () => {
    expect((await torna({ state: 'inventato', code: 'x' })).statusCode).toBe(400);
    ambito = 'openid email';
    let g = await comincia();
    expect((await torna({ state: g.id, code: 'x' })).body).toContain('permesso');
    ambito = PERMESSI;
    g = await comincia();
    const r = await torna({ state: g.id, error: '<script>alert(1)</script>', error_description: '<script>alert(2)</script>' });
    expect(r.body).not.toContain('<script>');
    g = await comincia();
    await torna({ state: g.id, error: 'access_denied' });
    expect((await stato(g.id)).error).toContain('annullato');
    g = await comincia();
    await torna({ state: g.id, error: 'access_denied', error_description: 'AADSTS90094: Admin consent is required' });
    expect((await stato(g.id)).error).toContain('amministratore');
    const altro = await ctx.entra('carlo');
    g = await comincia();
    expect((await api('GET', `/api/oauth/microsoft/start/${g.id}`, undefined, altro)).json.state).toBe('error');
    expect((await torna({ state: g.id, code: 'x' }, { cookie: altro })).statusCode).toBe(400);
    expect((await api('GET', '/api/accounts', undefined, altro)).json).toEqual([]);
    // With two users, without sign-in in this browser we first ask whose Posta this is.
    g = await comincia();
    expect((await torna({ state: g.id, code: 'x' })).body).toContain('<b>gina</b>');
    chi = 'senza-chiocciola';
    g = await comincia();
    expect((await torna({ state: g.id, code: 'x' }, { cookie })).statusCode).toBe(400);
    chi = GINA;
  });
});
