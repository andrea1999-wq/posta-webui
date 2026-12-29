import crypto from 'node:crypto';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, DiscoveredServers } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** What the PC and Android apps need: the alert channel and the server search. */
const gm = inject('greenmail');
const DORA = 'dora@example.com';
const XML = `<clientConfig version="1.1"><emailProvider id="x"><incomingServer type="imap"><hostname>imap.nota.it</hostname><port>993</port><socketType>SSL</socketType><username>%EMAILADDRESS%</username></incomingServer><outgoingServer type="smtp"><hostname>smtp.nota.it</hostname><port>465</port><socketType>SSL</socketType><username>%EMAILLOCALPART%</username></outgoingServer></emailProvider></clientConfig>`;

type Avviso = { id: number; data: { title?: string; body?: string; tag?: string; url?: string; type?: string; tags?: string[] } };
let ctx: Motore;
let cookie = '';
let conto: AccountView;
let archivio: http.Server;
const chieste: string[] = [];

const imap = async <T>(fn: (c: ImapFlow) => Promise<T>) => {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: DORA, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  try { return await fn(c); } finally { await c.logout(); }
};
const arriva = (oggetto: string) =>
  imap((c) => c.append('INBOX', Buffer.from(`From: Bruno <bruno@example.com>\r\nTo: ${DORA}\r\nSubject: ${oggetto}\r\nDate: ${new Date().toUTCString()}\r\nMessage-ID: <${crypto.randomUUID()}@example.com>\r\n\r\nciao\r\n`)));
const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const finche = async (fn: () => boolean, ms = 20_000) => {
  for (const fine = Date.now() + ms; Date.now() < fine; await new Promise((r) => setTimeout(r, 100))) if (fn()) return true;
  return false;
};

/** Connects as the app does and collects the alerts. */
async function app(da?: number, c = cookie, intestazioni: Record<string, string> = { 'x-posta': '1' }) {
  const stop = new AbortController();
  const r = await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications${da === undefined ? '' : `?da=${da}`}`, { headers: { cookie: c, ...intestazioni }, signal: stop.signal });
  const s = { status: r.status, tipo: r.headers.get('content-type') ?? '', avvisi: [] as Avviso[], pronto: 0, finito: false, chiudi: () => stop.abort() };
  void (async () => {
    let resto = '';
    try {
      for await (const p of r.body!.pipeThrough(new TextDecoderStream())) {
        resto += p;
        for (let i; (i = resto.indexOf('\n\n')) >= 0; resto = resto.slice(i + 2)) {
          const righe = Object.fromEntries(resto.slice(0, i).split('\n').map((x) => [x.slice(0, x.indexOf(':')), x.slice(x.indexOf(':') + 1).trim()]));
          if (righe.event === 'pronto') s.pronto = Number(righe.data);
          if (righe.event === 'avviso') s.avvisi.push(JSON.parse(righe.data!) as Avviso);
        }
      }
    } catch { /* closed by us */ }
    s.finito = true;
  })();
  return s;
}
const segno = () => ctx.righe('SELECT * FROM inbox_state WHERE account_id = ?', conto.id).length > 0;

beforeAll(async () => {
  archivio = http.createServer((req, res) => {
    const u = new URL(req.url!, 'http://x').searchParams.get('url')!;
    chieste.push(u);
    const x = u === 'https://autoconfig.thunderbird.net/v1.1/nota.it' ? XML : u === 'https://autoconfig.gira.it/mail/config-v1.1.xml' ? 'gira' : u.includes('enorme.it') ? 'x'.repeat(2_000_000) : null;
    if (x === 'gira') res.writeHead(302, { location: 'http://192.168.1.1/x' }).end();
    else res.writeHead(x ? 200 : 404).end(x ?? '');
  });
  await new Promise<void>((ok) => archivio.listen(0, '127.0.0.1', ok));
  ctx = new Motore({ POSTA_PROVA_RICERCA: `http://127.0.0.1:${(archivio.address() as AddressInfo).port}/` });
  await ctx.avvia();
  cookie = await ctx.entra();
  await api('PUT', '/api/preferences', { notificationContent: 'full' });
  await arriva('Vecchio, già in casella');
  const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: DORA, password: 'pw' });
  conto = (await api('POST', '/api/accounts', { name: 'Dora', displayName: 'Dora', email: DORA, color: '#123456', imap: server(gm.imapPort), smtp: server(gm.smtpPort), appendSent: false })).json;
});
afterAll(async () => { await ctx?.close(); archivio?.close(); });

describe('avvisi per le app', () => {
  it('chiede l\'accesso e l\'intestazione che un altro sito non può mandare', async () => {
    expect((await app(undefined, '')).status).toBe(401);
    expect((await app(undefined, cookie, {})).status).toBe(403);
  });

  it('avvisa della posta nuova, non di quella vecchia, e chiude l\'avviso quando la si legge', async () => {
    const a = await app();
    expect([a.status, a.tipo]).toEqual([200, 'text/event-stream']);
    expect(await finche(segno)).toBe(true);
    await arriva('Primo avviso');
    expect(await finche(() => a.avvisi.length > 0)).toBe(true);
    expect(a.avvisi[0]!.data).toMatchObject({ title: 'Bruno', body: 'Primo avviso' });
    expect(a.avvisi[0]!.data.url).toMatch(/^\/\?open=/);
    const [uidValidity, uid] = a.avvisi[0]!.data.url!.split('.').slice(1);
    await api('POST', '/api/messages/actions', { messages: [{ accountId: conto.id, folder: 'INBOX', uid: Number(uid), uidValidity }], action: { type: 'seen', value: true } });
    expect(await finche(() => a.avvisi.some((x) => x.data.type === 'clear' && x.data.tags!.includes(a.avvisi[0]!.data.tag!)), 50_000)).toBe(true);
    a.chiudi();
  });

  it('chi torna dopo un\'interruzione riceve ciò che ha perso, una volta sola', async () => {
    const [a, b] = [await app(), await app()];
    await arriva('Visto da entrambi');
    expect(await finche(() => a.avvisi.length > 0 && b.avvisi.length > 0)).toBe(true);
    const ultimo = b.avvisi.at(-1)!.id;
    b.chiudi();
    await arriva('Perso da uno');
    expect(await finche(() => a.avvisi.some((x) => x.data.body === 'Perso da uno'))).toBe(true);
    const c = await app(ultimo);
    expect(await finche(() => c.avvisi.length > 0)).toBe(true);
    await new Promise((r) => setTimeout(r, 1500));
    expect(c.avvisi.filter((x) => x.data.type !== 'clear').map((x) => x.data.body)).toEqual(['Perso da uno']);
    a.chiudi(); c.chiudi();
  });

  it('avvisa il telefono anche con la pagina aperta davanti sul computer', async () => {
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    ws.send(JSON.stringify({ type: 'presence', active: true }));
    await new Promise((r) => setTimeout(r, 300));
    const a = await app();
    await arriva('Con il sito aperto');
    expect(await finche(() => a.avvisi.some((x) => x.data.body?.includes('Con il sito aperto')))).toBe(true);
    a.chiudi();
    ws.close();
  });

  it('annuncia anche ciò che è arrivato mentre nessuna app era collegata', async () => {
    const a = await app();
    expect(await finche(segno)).toBe(true);
    a.chiudi();
    // Watching stops by itself after twenty seconds without anyone.
    await new Promise((r) => setTimeout(r, 22_000));
    await arriva('Arrivato nel silenzio');
    const b = await app(Date.now() - 60_000);
    expect(await finche(() => b.avvisi.some((x) => x.data.body === 'Arrivato nel silenzio'))).toBe(true);
    b.chiudi();
  });

  it('non passa niente a un altro utente e si chiude con la sessione', async () => {
    const altro = await ctx.entra('estraneo');
    const [mio, suo] = [await app(), await app(undefined, altro)];
    await arriva('Solo per Dora');
    expect(await finche(() => mio.avvisi.length > 0)).toBe(true);
    expect(suo.avvisi).toEqual([]);
    await api('POST', '/auth/logout', {}, altro);
    expect(await finche(() => suo.finito)).toBe(true);
    expect((await app(undefined, altro)).status).toBe(401);
    mio.chiudi();
  });

  it('un utente non può aprire canali all\'infinito', async () => {
    const molti = await ctx.entra('tanti');
    const l = await Promise.all(Array.from({ length: 25 }, () => app(undefined, molti)));
    expect(l.filter((x) => x.status === 200)).toHaveLength(20);
    expect(l.filter((x) => x.status === 429)).toHaveLength(5);
    l.forEach((x) => x.chiudi());
  });
});

describe('ricerca dei server', () => {
  const cerca = (email: string) => api('POST', '/api/accounts/discover', { email });
  it('trova i server e non rivela l\'indirizzo a nessuno', async () => {
    chieste.length = 0;
    const { status, json } = (await cerca('Anna@Nota.it')) as { status: number; json: { found: DiscoveredServers } };
    expect(status).toBe(200);
    expect(json.found).toEqual({ imap: { host: 'imap.nota.it', port: 993, tls: 'tls', user: 'Anna@Nota.it' }, smtp: { host: 'smtp.nota.it', port: 465, tls: 'tls', user: 'Anna' }, source: 'thunderbird', check: false, oauthOnly: false });
    expect(chieste.length).toBeGreaterThan(0);
    expect(chieste.join().toLowerCase()).not.toContain('anna');
  });
  it('quando non trova nulla lo dice, senza errori', async () => {
    for (const e of ['a@ignota.it', 'a@gira.it', 'a@enorme.it']) expect((await cerca(e)).json).toEqual({ found: null });
    expect(chieste.some((u) => u.includes('192.168'))).toBe(false);
  });
  it('rifiuta indirizzi interni o rotti e chi esagera', async () => {
    for (const e of ['anna', 'a@127.0.0.1', 'a@[::1]', 'a@x.it/../y']) expect((await cerca(e)).status, e).toBe(400);
    const stati = await Promise.all(Array.from({ length: 45 }, () => cerca('a@ignota.it').then((r) => r.status)));
    expect(stati).toContain(429);
  });
});
