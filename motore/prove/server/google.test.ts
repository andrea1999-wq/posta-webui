import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView } from '../../../webui/shared/types.js';
import { Motore } from './motore.js';
import { ascolta, finto, imapFinto, smtpFinto } from './oauth-finto.js';

/** Accesso alle caselle Gmail dal sito di Google, contro un Google finto. */
const gm = inject('greenmail');
const GINA = 'gina@gmail.com';
const ID = '123-abc.apps.googleusercontent.com';
const SEGRETO = 'segreto-dell-app';
const PERMESSI = 'openid https://mail.google.com/ https://www.googleapis.com/auth/userinfo.email';
const f = finto();
const chieste: { dove: string; q: Record<string, string> }[] = [];
let [ambito, revocato, chi, verificata, rinnovo] = [PERMESSI, false, GINA, true, true];
/** Come lo scarica dalla console di Google chi gestisce il server. */
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'posta-google-')), 'google.json');
let google: http.Server;
let ctx: Motore;
let cookie = '';
let porte = { imap: 0, smtp: 0 };

const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const comincia = async (c = cookie) => {
  const { json } = await api('POST', '/api/oauth/google/start', { color: '#112233', displayName: 'Gina', email: '' }, c);
  return { id: json.id as string, u: new URL(json.url) };
};
const torna = (q: Record<string, string>, headers: Record<string, string> = {}) => ctx.inject({ method: 'GET', url: `/auth/google/ritorno?${new URLSearchParams(q)}`, headers });
const conferma = (q: Record<string, string>, headers: Record<string, string> = {}) => ctx.inject({ method: 'POST', url: '/auth/google/ritorno', headers: { 'content-type': 'application/x-www-form-urlencoded', ...headers }, payload: new URLSearchParams(q).toString() });
const stato = async (id: string) => (await api('GET', `/api/oauth/google/start/${id}`)).json;
const caselle = async (c = cookie) => (await api('GET', '/api/accounts', undefined, c)).json as AccountView[];
const scambi = () => chieste.filter((x) => x.q.grant_type === 'authorization_code').length;

beforeAll(async () => {
  porte = { imap: await imapFinto(gm, f), smtp: await smtpFinto(gm, f) };
  google = http.createServer((req, res) => {
    let b = '';
    req.on('data', (d) => (b += d)).on('end', () => {
      const q = Object.fromEntries(new URLSearchParams(b));
      const dove = new URL(req.url!, 'http://x').pathname;
      chieste.push({ dove, q });
      const di = (codice: number, v: unknown) => res.writeHead(codice, { 'content-type': 'application/json' }).end(JSON.stringify(v));
      if (dove === '/revoke') return di(200, {});
      if (q.client_id !== ID || q.client_secret !== SEGRETO) return di(401, { error: 'invalid_client' });
      if (q.grant_type === 'refresh_token') return revocato ? di(400, { error: 'invalid_grant', error_description: 'Token has been expired or revoked.' }) : di(200, { access_token: f.buono, expires_in: 3600 });
      const id = Buffer.from(JSON.stringify({ aud: ID, email: chi, email_verified: verificata })).toString('base64url');
      di(200, { access_token: f.buono, ...(rinnovo ? { refresh_token: `rinnovo-${chieste.length}` } : {}), scope: ambito, id_token: `x.${id}.y` });
    });
  });
  await ascolta(google);
  fs.writeFileSync(file, JSON.stringify({ web: { client_id: ID, client_secret: SEGRETO, redirect_uris: [] } }));
  ctx = new Motore({ POSTA_GOOGLE_FILE: file, POSTA_PROVA_GOOGLE: `http://127.0.0.1:${(google.address() as AddressInfo).port}/?imap=${porte.imap}&smtp=${porte.smtp}` });
  await ctx.avvia();
  cookie = await ctx.entra('gina');
});
afterAll(async () => {
  await ctx.close();
  for (const s of [google, ...f.vicini]) s.close();
  fs.rmSync(path.dirname(file), { recursive: true });
});

describe('accesso con Google', () => {
  let conto: AccountView;
  it("l'accesso è acceso per tutti dal server: chi usa Posta non vede né imposta l'app", async () => {
    const io = (await api('GET', '/api/me')).json;
    expect(io.oauth).toEqual(['google']);
    expect(JSON.stringify(io)).not.toMatch(/segreto|googleusercontent/);
    for (const m of ['GET', 'PUT']) expect((await ctx.inject({ method: m, url: '/api/oauth/google', headers: { cookie, 'x-posta': '1' } })).statusCode).toBe(404);
    expect((await api('POST', '/api/oauth/altro/start', { color: '#112233' })).status).toBe(404);
    expect((await api('POST', '/api/oauth/google/start', { color: '#112233' }, '')).status).toBe(401);
  });
  it('le pagine che Google chiede si vedono senza entrare', async () => {
    for (const [p, t] of [['/informazioni', 'Posta non vede la password'], ['/privacy', 'Limited Use'], ['/condizioni', 'AGPL']]) {
      const r = await ctx.inject({ method: 'GET', url: p! });
      expect(r.statusCode).toBe(200);
      expect(r.body).toContain(t);
      expect(r.body).not.toMatch(/gina|<script/);
      expect(r.headers['content-security-policy']).toContain("default-src 'self'");
    }
  });
  it('collega la casella, anche dal browser aperto da una app', async () => {
    const { id, u } = await comincia();
    expect(Object.fromEntries(u.searchParams)).toMatchObject({ client_id: ID, access_type: 'offline', code_challenge_method: 'S256', scope: 'openid email https://mail.google.com/' });
    expect(u.toString()).not.toContain(SEGRETO);
    expect(await stato(id)).toEqual({ state: 'wait' });
    // Con un utente solo non c'è nessuno con cui confondersi: niente domande.
    const r = await torna({ state: id, code: 'codice', scope: PERMESSI });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain(GINA);
    expect(r.headers['referrer-policy']).toBe('no-referrer');
    const { q } = chieste.findLast((x) => x.q.grant_type === 'authorization_code')!;
    expect(crypto.createHash('sha256').update(q.code_verifier!).digest('base64url')).toBe(u.searchParams.get('code_challenge'));
    expect(await stato(id)).toMatchObject({ state: 'done', warning: null });
    [conto] = (await caselle()) as [AccountView];
    // Gmail mette da solo i messaggi spediti in Inviati.
    expect(conto).toMatchObject({ email: GINA, oauth: 'google', displayName: 'Gina', appendSent: false });
    expect(JSON.stringify(conto)).not.toMatch(/rinnovo|gettone|segreto/);
    expect(new Set(f.accessi.map((a) => `${a.dove} ${a.user} ${a.token}`))).toEqual(new Set([`imap ${GINA} ${f.buono}`, `smtp ${GINA} ${f.buono}`]));
    // Lo stesso ritorno non vale due volte.
    expect((await torna({ state: id, code: 'codice' })).statusCode).toBe(400);
  });
  it('legge senza chiedere a Google un gettone ogni volta', async () => {
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: GINA, pass: 'x' }, logger: false });
    await c.connect();
    await c.append('INBOX', Buffer.from(`From: b@example.com\r\nTo: ${GINA}\r\nSubject: Da Google\r\nMessage-ID: <g1@x>\r\n\r\nciao\r\n`));
    await c.logout();
    const prima = chieste.length;
    expect(JSON.stringify((await api('GET', '/api/messages')).json)).toContain('Da Google');
    expect((await api('GET', '/api/folders')).status).toBe(200);
    expect(chieste.length).toBe(prima);
  });
  it('modificandola il gettone non può andare a un altro server', async () => {
    const via = { host: '127.0.0.1', port: 1, tls: 'none', user: 'ladro' };
    const r = await api('PUT', `/api/accounts/${conto.id}`, { ...conto, name: 'Mia', imap: via, smtp: via, oauth: null });
    expect(r.status).toBe(200);
    expect(r.json).toMatchObject({ name: 'Mia', email: GINA, oauth: 'google', imap: conto.imap });
    const finta = await api('POST', '/api/accounts', { ...conto, oauth: 'google', imap: { ...conto.imap, password: 'x' }, smtp: { ...conto.smtp, password: 'x' } });
    expect(finta.status).toBe(502);
  });
  it('un gettone scaduto si rinnova da solo; se Google revoca lo dice, e ricollegando torna la stessa casella', async () => {
    f.buono = 'gettone-2';
    await ctx.ferma('SIGTERM');
    await ctx.avvia();
    expect((await api('GET', '/api/folders')).status).toBe(200);
    expect(f.accessi.at(-1)!.token).toBe('gettone-2');
    revocato = true;
    await ctx.ferma('SIGTERM');
    await ctx.avvia();
    expect(JSON.stringify(await api('GET', '/api/folders'))).toContain('ricollegala');
    revocato = false;
    const { id } = await comincia();
    expect((await torna({ state: id, code: 'c' })).statusCode).toBe(200);
    expect(await stato(id)).toMatchObject({ state: 'done', accountId: conto.id });
    expect(await caselle()).toHaveLength(1);
  });
  it('una casella con la password passa a Google e la password sparisce; una con lo stesso indirizzo altrove resta', async () => {
    const mette = (id: string, email: string, porta: number, n: number) =>
      ctx.scrivi(`INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at)
        SELECT '${id}', user_id, 'Vecchia', 'Io', '${email}', '#445566', json_set(imap, '$.host', '${n ? 'imap.altrove.it' : '127.0.0.1'}', '$.port', ${porta}, '$.user', '${email}'), x'0102', smtp, x'0102', 1, 5, 1 FROM accounts WHERE id = '${conto.id}'`);
    await ctx.ferma('SIGTERM');
    mette('conpassword', 'anna@gmail.com', porte.imap, 0);
    mette('altrove', 'luca@gmail.com', 993, 1);
    await ctx.avvia();
    for (const [email, id, quante] of [['anna@gmail.com', 'conpassword', 3], ['luca@gmail.com', null, 4]] as const) {
      chi = email;
      const g = await comincia();
      expect((await torna({ state: g.id, code: 'c' })).statusCode).toBe(200);
      const s = await stato(g.id);
      if (id) expect(s.accountId).toBe(id);
      const l = await caselle();
      expect(l).toHaveLength(quante);
      expect(l.find((x) => x.id === s.accountId)).toMatchObject({ email, oauth: 'google', appendSent: false, ...(id ? { name: 'Vecchia', color: '#445566' } : {}) });
    }
    expect(ctx.righe("SELECT hex(imap_password) h FROM accounts WHERE id = 'conpassword'")[0]!.h).not.toBe('0102');
    expect((await caselle()).find((x) => x.id === 'altrove')).toMatchObject({ oauth: null, name: 'Vecchia' });
    chi = GINA;
  });
  it('togliendo la casella il permesso si chiude anche da Google', async () => {
    const anna = (await caselle()).find((x) => x.email === 'anna@gmail.com')!;
    expect((await api('DELETE', `/api/accounts/${anna.id}`)).status).toBe(200);
    const r = chieste.filter((x) => x.dove === '/revoke');
    expect(r).toHaveLength(1);
    expect(r[0]!.q.token).toMatch(/^rinnovo-/);
    expect(r[0]!.q).not.toHaveProperty('client_secret');
  });
  it('rifiuta stati inventati, permessi mancanti, indirizzi non verificati e annullamenti', async () => {
    expect((await torna({ state: 'inventato', code: 'x' })).statusCode).toBe(400);
    const prova = async (cambia: () => void, testo: string) => {
      cambia();
      const g = await comincia();
      const r = await torna({ state: g.id, code: 'x' });
      expect(r.statusCode).toBe(400);
      expect((await stato(g.id)).error).toContain(testo);
      [ambito, chi, verificata, rinnovo] = [PERMESSI, GINA, true, true];
    };
    await prova(() => (ambito = 'openid https://www.googleapis.com/auth/userinfo.email'), 'permesso');
    await prova(() => (verificata = false), 'di chi è la casella');
    await prova(() => (chi = 'senza-chiocciola'), 'di chi è la casella');
    await prova(() => (rinnovo = false), 'duraturo');
    let g = await comincia();
    expect((await torna({ state: g.id, error: '<script>alert(1)</script>' })).body).not.toContain('<script>');
    g = await comincia();
    await torna({ state: g.id, error: 'access_denied' });
    expect((await stato(g.id)).error).toContain('annullato');
    // Il ritorno di un servizio non vale per l'altro.
    g = await comincia();
    expect((await ctx.inject({ method: 'GET', url: `/auth/microsoft/ritorno?state=${g.id}&code=x` })).statusCode).toBe(400);
    expect(await stato(g.id)).toEqual({ state: 'wait' });
  });
  it('con più utenti nessuno si prende la casella di un altro con un collegamento mandato', async () => {
    const carlo = await ctx.entra('carlo');
    const quante = (await caselle()).length;
    let g = await comincia();
    expect((await api('GET', `/api/oauth/google/start/${g.id}`, undefined, carlo)).json.state).toBe('error');
    // Carlo apre il collegamento di Gina nel browser in cui è entrato: rifiutato.
    let usati = scambi();
    expect((await torna({ state: g.id, code: 'x' }, { cookie: carlo, 'sec-fetch-site': 'cross-site' })).statusCode).toBe(400);
    expect(scambi()).toBe(usati);
    // In un browser senza accesso si chiede prima di chi è questa Posta, senza usare il codice.
    g = await comincia();
    const codice = '4/0"><script>alert(1)</script>';
    const r = await torna({ state: g.id, code: codice });
    expect(r.statusCode).toBe(200);
    expect(r.body).toContain('<b>gina</b>');
    expect(r.body).not.toContain('<script>');
    expect(r.headers['x-frame-options']).toBe('DENY');
    expect(scambi()).toBe(usati);
    expect(await stato(g.id)).toEqual({ state: 'wait' });
    // Un altro sito non può confermare al posto suo.
    for (const s of ['cross-site', 'same-site']) expect((await conferma({ state: g.id, code: codice }, { 'sec-fetch-site': s })).statusCode).toBe(403);
    expect(scambi()).toBe(usati);
    expect((await conferma({ state: g.id, code: codice }, { 'sec-fetch-site': 'same-origin' })).statusCode).toBe(200);
    expect(chieste.at(-1)!.q.code ?? chieste.findLast((x) => x.q.code)!.q.code).toBe(codice);
    expect((await conferma({ state: g.id, code: codice })).statusCode).toBe(400);
    // Chi è entrato nello stesso browser non deve confermare niente.
    g = await comincia();
    usati = scambi();
    expect((await torna({ state: g.id, code: 'x' }, { cookie, 'sec-fetch-site': 'cross-site' })).body).toContain('è in Posta');
    expect(scambi()).toBe(usati + 1);
    expect(await caselle()).toHaveLength(quante);
    expect(await caselle(carlo)).toEqual([]);
  });
  it('nel registro del server non finiscono gettoni, codici o segreti', () => {
    expect(ctx.diario).not.toMatch(/rinnovo-\d|gettone-\d|segreto-dell-app|codice/);
  });
});
