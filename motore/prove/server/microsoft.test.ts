import crypto from 'node:crypto';
import http from 'node:http';
import net, { type AddressInfo } from 'node:net';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView } from '../../../shared/types.js';
import { Motore } from './motore.js';

/** Accesso alle caselle Microsoft dal loro sito, contro un Microsoft finto. */
const gm = inject('greenmail');
const GINA = 'gina@contoso.com';
const ID = '11111111-2222-3333-4444-555555555555';
const PERMESSI = 'https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send';
const PERSONALI = '9188040d-6c67-4c5b-b112-36a304b66dad';
let ctx: Motore;
let cookie = '';
const chieste: Record<string, string>[] = [];
const accessi: { dove: string; user: string; token: string }[] = [];
let buono = 'gettone-1';
let ambito = PERMESSI;
let revocato = false;
let smtpSpento = false;
let org = 'una-azienda';
let chi = GINA;
const vicini: net.Server[] = [];
let microsoft: http.Server;

const ascolta = (s: net.Server) => new Promise<number>((ok) => s.listen(0, '127.0.0.1', () => ok((s.address() as AddressInfo).port)));
const leggiX = (b64: string) => /^user=(.*?)\x01auth=Bearer (.*?)\x01\x01$/.exec(Buffer.from(b64, 'base64').toString())!;

/** Davanti a GreenMail: capisce XOAUTH2 e per il resto passa tutto. */
function imapFinto() {
  const s = net.createServer((c) => {
    const d = net.connect(gm.imapPort, gm.host);
    let tag = '';
    let dentro = false;
    d.pipe(c);
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const r = b.toString('latin1');
      const m = /^(\S+) AUTHENTICATE XOAUTH2\r\n$/.exec(r);
      if (dentro) return void d.write(b);
      if (m) return void ((tag = m[1]!), c.write('+ \r\n'));
      if (tag && r === '\r\n') return void (c.write(`${tag} NO Invalid credentials\r\n`), (tag = ''));
      if (tag) {
        const [, user, token] = leggiX(r.trim())!;
        accessi.push({ dove: 'imap', user: user!, token: token! });
        if (token !== buono) return void c.write(`+ ${Buffer.from('{"status":"400"}').toString('base64')}\r\n`);
        dentro = true;
        return void d.write(`${tag} LOGIN "${user}" "x"\r\n`);
      }
      if (/ LOGIN /.test(r)) return void c.write(`${r.split(' ')[0]} NO niente password\r\n`);
      d.write(b);
    });
  });
  vicini.push(s);
  return ascolta(s);
}
function smtpFinto() {
  const s = net.createServer((c) => {
    const d = net.connect(gm.smtpPort, gm.host);
    d.on('data', (b) => c.write(b.toString('latin1').replace(/^250[ -](.*)\r\n/, (r) => (/^250[ -]\S*\s?hello|localhost|127/i.test(r) ? `250-finto\r\n250 AUTH XOAUTH2\r\n` : r)), 'latin1'));
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const m = /^AUTH XOAUTH2 (\S+)\r\n$/.exec(b.toString('latin1'));
      if (!m) return void d.write(b);
      const [, user, token] = leggiX(m[1]!)!;
      accessi.push({ dove: 'smtp', user: user!, token: token! });
      c.write(smtpSpento ? '535 5.7.139 Authentication unsuccessful, SmtpClientAuthentication is disabled for the Tenant.\r\n' : token === buono ? '235 ok\r\n' : '535 no\r\n');
    });
  });
  vicini.push(s);
  return ascolta(s);
}
const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const comincia = async (c = cookie) => {
  const { json } = await api('POST', '/api/microsoft/start', { color: '#112233', displayName: 'Gina', email: '' }, c);
  return { id: json.id as string, u: new URL(json.url) };
};
/** Senza cookie: è il browser di sistema aperto dalle app. */
const torna = (q: Record<string, string>, headers: Record<string, string> = {}) => ctx.inject({ method: 'GET', url: `/auth/microsoft/ritorno?${new URLSearchParams(q)}`, headers });
const stato = async (id: string) => (await api('GET', `/api/microsoft/start/${id}`)).json;

beforeAll(async () => {
  const [i, s] = [await imapFinto(), await smtpFinto()];
  microsoft = http.createServer((req, res) => {
    let b = '';
    req.on('data', (d) => (b += d)).on('end', () => {
      const q = Object.fromEntries(new URLSearchParams(b));
      chieste.push(q);
      const di = (codice: number, v: unknown) => res.writeHead(codice, { 'content-type': 'application/json' }).end(JSON.stringify(v));
      if (q.client_id !== ID) return di(400, { error: 'unauthorized_client', error_description: 'AADSTS700016: x' });
      if (q.grant_type === 'refresh_token') return revocato ? di(400, { error: 'invalid_grant', error_description: 'AADSTS700082: scaduto' }) : di(200, { access_token: buono, refresh_token: `rinnovo-${chieste.length}`, expires_in: 3600 });
      const id = Buffer.from(JSON.stringify({ aud: ID, preferred_username: chi, tid: org })).toString('base64url');
      di(200, { access_token: buono, refresh_token: `rinnovo-${chieste.length}`, scope: ambito, id_token: `x.${id}.y` });
    });
  });
  await ascolta(microsoft);
  ctx = new Motore({ POSTA_PROVA_MICROSOFT: `http://127.0.0.1:${(microsoft.address() as AddressInfo).port}/?imap=${i}&smtp=${s}` });
  await ctx.avvia();
  cookie = await ctx.entra('gina');
});
afterAll(async () => {
  await ctx.close();
  for (const s of [microsoft, ...vicini]) s.close();
});

describe('accesso con Microsoft', () => {
  let conto: AccountView;
  it("l'app si imposta una volta sola e solo con un ID vero", async () => {
    expect((await api('GET', '/api/microsoft')).json).toEqual({ configured: false, clientId: null, redirectUri: `${ctx.base}/auth/microsoft/ritorno` });
    expect((await api('POST', '/api/microsoft/start', { color: '#112233' })).status).toBe(400);
    expect((await api('PUT', '/api/microsoft', { clientId: 'altro' })).status).toBe(400);
    expect((await api('PUT', '/api/microsoft', { clientId: ` ${ID} ` })).status).toBe(200);
    expect((await api('GET', '/api/microsoft')).json).toMatchObject({ configured: true, clientId: ID });
    expect((await api('GET', '/api/microsoft', undefined, '')).status).toBe(401);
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
    // Exchange non copia da solo in Inviati.
    expect(conto).toMatchObject({ email: GINA, microsoft: true, displayName: 'Gina', appendSent: true });
    expect(JSON.stringify(conto)).not.toMatch(/rinnovo|gettone/);
    expect(new Set(accessi.map((a) => `${a.dove} ${a.user} ${a.token}`))).toEqual(new Set([`imap ${GINA} ${buono}`, `smtp ${GINA} ${buono}`]));
    // Lo stesso ritorno non vale due volte.
    expect((await torna({ state: u.searchParams.get('state')!, code: 'codice' })).statusCode).toBe(400);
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
    const r = await api('PUT', `/api/accounts/${conto.id}`, { ...conto, name: 'Mia', imap: via, smtp: via, microsoft: false });
    expect(r.status).toBe(200);
    expect(r.json).toMatchObject({ name: 'Mia', email: GINA, microsoft: true, imap: conto.imap });
    const finta = await api('POST', '/api/accounts', { ...conto, microsoft: true, imap: { ...conto.imap, password: 'x' }, smtp: { ...conto.smtp, password: 'x' } });
    expect(finta.status).toBe(502);
  });
  it('salva il gettone di rinnovo nuovo a ogni uso', async () => {
    buono = 'gettone-2';
    for (let i = 0; i < 2; i++) {
      await ctx.ferma('SIGTERM');
      await ctx.avvia();
      const usati = chieste.length;
      expect((await api('GET', '/api/folders')).status).toBe(200);
      expect(accessi.at(-1)!.token).toBe('gettone-2');
      const q = chieste[usati]!;
      expect(q.grant_type).toBe('refresh_token');
      // La seconda volta usa quello ricevuto alla prima, non quello di partenza.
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
    smtpSpento = true;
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
    [smtpSpento, chi, org] = [false, GINA, 'una-azienda'];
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
    expect((await api('GET', `/api/microsoft/start/${g.id}`, undefined, altro)).json.state).toBe('error');
    expect((await torna({ state: g.id, code: 'x' }, { cookie: altro })).statusCode).toBe(400);
    expect((await api('GET', '/api/accounts', undefined, altro)).json).toEqual([]);
    chi = 'senza-chiocciola';
    g = await comincia();
    expect((await torna({ state: g.id, code: 'x' })).statusCode).toBe(400);
    chi = GINA;
  });
});
