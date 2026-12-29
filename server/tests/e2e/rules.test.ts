import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { ListResponse, ServerEvent, StarRule } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** Rules that star messages by themselves, and how many starred ones are still unread. */
const gm = inject('greenmail');
const UNA = 'una.regole@example.com';
const DUE = 'due.regole@example.com';
let ctx: Motore;
let cookie = '';
let chiudi = () => {};
const eventi: ServerEvent[] = [];

async function api<T>(method: string, url: string, body?: unknown) {
  const r = await ctx.inject({ method, url, headers: { cookie, 'x-posta': '1', 'content-type': 'application/json' }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
async function conImap<T>(utente: string, fn: (c: ImapFlow) => Promise<T>) {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: utente, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  try { return await fn(c); } finally { await c.logout(); }
}
const arriva = (utente: string, oggetto: string, testo = 'niente', flag: string[] = [], da = 'Ditta <conti@ditta.example>', tipo = 'text/plain') =>
  conImap(utente, (c) => c.append('INBOX', Buffer.from(`From: ${da}\r\nTo: ${utente}\r\nSubject: ${oggetto}\r\nMessage-ID: <${Math.random()}@example.com>\r\nDate: ${new Date().toUTCString()}\r\nMIME-Version: 1.0\r\nContent-Type: ${tipo}; charset=utf-8\r\n\r\n${testo}\r\n`), flag));
const stellate = async () => (await api<ListResponse>('GET', '/api/messages?folder=%5CFlagged')).json.messages.map((m) => m.subject).sort();
/** On the mail server, not in what the program remembers. */
const conStella = (utente: string) => conImap(utente, async (c) => {
  await c.mailboxOpen('INBOX');
  const l: string[] = [];
  for await (const m of c.fetch('1:*', { envelope: true, flags: true })) if (m.flags!.has('\\Flagged')) l.push(m.envelope!.subject!);
  return l.sort();
});
const daLeggere = async () => (await api<{ unread: number }>('GET', '/api/starred/unread')).json.unread;
async function finche<T>(leggi: () => Promise<T>, atteso: T) {
  const fine = Date.now() + 15_000;
  for (;;) {
    const v = await leggi();
    if (JSON.stringify(v) === JSON.stringify(atteso) || Date.now() > fine) return expect(v).toEqual(atteso);
    await new Promise((r) => setTimeout(r, 250));
  }
}
type Esito = { rules: StarRule[]; starred: number; unreachable: string[] };
const regola = (conditions: StarRule['conditions'], all = true, existing = false) => api<Esito>('POST', '/api/star-rules', { all, conditions, existing });

describe('regole per le contrassegnate', () => {
  beforeAll(async () => {
    ctx = new Motore();
    await ctx.avvia();
    cookie = await ctx.entra('regole');
    await arriva(UNA, 'Fattura vecchia');
    await arriva(DUE, 'Altro vecchio', 'dentro c’è la fattura');
    for (const [name, email] of [['Una', UNA], ['Due', DUE]]) {
      const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: email, password: 'x' });
      expect((await api('POST', '/api/accounts', { name, displayName: name, email, color: '#123456', imap: s(gm.imapPort), smtp: s(gm.smtpPort), appendSent: false })).status).toBe(200);
    }
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    ws.on('message', (d) => eventi.push(JSON.parse(String(d)) as ServerEvent));
    chiudi = () => ws.terminate();
  });
  afterAll(async () => {
    chiudi();
    await ctx?.close();
  });

  it('una regola nuova vale da adesso in poi, in tutte le caselle, e la pagina lo viene a sapere', async () => {
    const r = await regola([{ in: 'subject', words: ' fattur ' }]);
    expect(r.status).toBe(200);
    expect(r.json).toMatchObject({ starred: 0, unreachable: [], rules: [{ all: true, conditions: [{ in: 'subject', words: 'fattur' }] }] });
    expect(await stellate()).toEqual([]);
    eventi.length = 0;
    await arriva(UNA, 'Le FATTURE di maggio');
    await arriva(DUE, 'Fattura 12');
    await arriva(DUE, 'Manifattura');
    await finche(stellate, ['Fattura 12', 'Le FATTURE di maggio']);
    expect(await conStella(DUE)).toEqual(['Fattura 12']);
    expect(eventi.some((e) => e.type === 'mailbox')).toBe(true);
    expect(await daLeggere()).toBe(2);
  });
  it('combina oggetto, testo e mittente', async () => {
    await regola([{ in: 'subject', words: 'riunione' }, { in: 'text', words: 'perché' }, { in: 'from', words: '@ditta.example' }]);
    await arriva(UNA, 'Riunione uno', '<p>Ecco <b>PERCHE</b> ci vediamo</p>', [], undefined, 'text/html');
    await arriva(UNA, 'Riunione due', 'senza la parola');
    await arriva(UNA, 'Riunione tre', 'ecco perché', [], 'Altri <x@altri.example>');
    await finche(() => conStella(UNA), ['Le FATTURE di maggio', 'Riunione uno']);
  });
  it('ne basta una, e a richiesta vale anche per la posta che c’è già', async () => {
    const r = await regola([{ in: 'any', words: 'fattura' }, { in: 'subject', words: 'introvabile' }], false, true);
    expect(r.json.starred).toBe(2);
    expect(await conStella(UNA)).toEqual(['Fattura vecchia', 'Le FATTURE di maggio', 'Riunione uno']);
    expect(await conStella(DUE)).toEqual(['Altro vecchio', 'Fattura 12']);
    expect(await stellate()).toHaveLength(5);
  });
  it('la stella tolta a mano non torna, e quelle lette non si contano', async () => {
    const l = (await api<ListResponse>('GET', '/api/messages?folder=%5CFlagged')).json.messages;
    const fai = (oggetto: string, action: object) => {
      const { accountId, folder, uid, uidValidity } = l.find((m) => m.subject === oggetto)!;
      return api('POST', '/api/messages/actions', { messages: [{ accountId, folder, uid, uidValidity }], action });
    };
    await fai('Fattura 12', { type: 'flagged', value: false });
    await fai('Riunione uno', { type: 'seen', value: true });
    expect(await daLeggere()).toBe(3);
    await arriva(DUE, 'Fattura 13');
    await finche(() => conStella(DUE), ['Altro vecchio', 'Fattura 13']);
    expect(await daLeggere()).toBe(4);
  });
  it('tolta la regola non succede più niente; le parole stanno cifrate', async () => {
    const salvate = ctx.righe('SELECT data FROM star_rules').map((r) => Buffer.from(r.data as Uint8Array).toString('latin1')).join();
    expect(salvate.length).toBeGreaterThan(50);
    expect(salvate).not.toMatch(/fattur|riunione/);
    for (const { id } of (await api<StarRule[]>('GET', '/api/star-rules')).json) await api('DELETE', `/api/star-rules/${id}`);
    expect((await api('GET', '/api/star-rules')).json).toEqual([]);
    await arriva(DUE, 'Fattura 14');
    await new Promise((r) => setTimeout(r, 1500));
    // Starting again later doesn't touch what arrived without rules.
    expect((await regola([{ in: 'subject', words: 'fattura' }])).json.starred).toBe(0);
    await arriva(DUE, 'Fattura 15');
    await finche(() => conStella(DUE), ['Altro vecchio', 'Fattura 13', 'Fattura 15']);
  });
  it('rifiuta regole senza senso, e ognuno vede solo le sue', async () => {
    for (const c of [[], [{ in: 'any', words: 'a' }], Array(11).fill({ in: 'any', words: 'bene' })]) expect((await regola(c)).status).toBe(400);
    expect((await regola([{ in: 'altrove' as 'any', words: 'bene' }])).status).toBe(400);
    const { id } = (await api<StarRule[]>('GET', '/api/star-rules')).json[0]!;
    const mio = cookie;
    cookie = await ctx.entra('altra');
    expect((await api('GET', '/api/star-rules')).json).toEqual([]);
    await api('DELETE', `/api/star-rules/${id}`);
    cookie = mio;
    expect((await api<StarRule[]>('GET', '/api/star-rules')).json).toHaveLength(1);
  });
});
