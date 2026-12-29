import crypto from 'node:crypto';
import net, { type AddressInfo } from 'node:net';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { ListResponse, ServerEvent } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/**
 * The list must never wait for the search of the rest of the conversations: on some servers it takes tens of seconds.
 * In front of GreenMail there's a relay that slows it down or refuses it, and can pose as Gmail.
 */
const gm = inject('greenmail');
const modo = { attesa: 0, rifiuta: false, sorda: false, gmail: false, tarda: 0, outlook: false, segna: 0 };
let comandi: string[] = [];
let collegati = 0;
let ctx: Motore;
let cookie = '';
let porta = 0;
let passante: net.Server;

const numeri = (s: string) => s.split(',').flatMap((x) => { const [a, b] = x.split(':').map(Number); return Array.from({ length: (b ?? a!) - a! + 1 }, (_, i) => a! + i); });
const H = { 'x-posta': '1', 'content-type': 'application/json' };
const server = (user: string, port: number) => ({ host: gm.host, port, tls: 'none' as const, user, password: 'pw' });

async function casella(nome: string) {
  const email = `${nome}@example.com`;
  const r = await ctx.inject({ method: 'POST', url: '/api/accounts', headers: { ...H, cookie }, payload: JSON.stringify({ name: nome, displayName: nome, email, color: '#123456', imap: server(email, porta), smtp: server(email, gm.smtpPort), appendSent: false }) });
  expect(r.statusCode, r.body).toBe(200);
  return (JSON.parse(r.body) as { id: string }).id;
}
async function conImap(nome: string, fn: (c: ImapFlow) => Promise<unknown>) {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: `${nome}@example.com`, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  try { await fn(c); } finally { await c.logout(); }
}
const crudo = (id: string, oggetto: string, padre?: string) => Buffer.from(`From: uno@example.com\r\nTo: due@example.com\r\nSubject: ${oggetto}\r\nDate: ${new Date().toUTCString()}\r\nMessage-ID: <${id}@example.com>\r\n${padre ? `In-Reply-To: <${padre}@example.com>\r\nReferences: <${padre}@example.com>\r\n` : ''}Content-Type: text/plain\r\n\r\nciao\r\n`);
/** A question in the inbox, my reply only in Sent and an unrelated message. */
async function riempi(nome: string) {
  const id = `${nome}-${crypto.randomUUID().slice(0, 8)}`;
  await conImap(nome, async (c) => {
    await c.mailboxCreate('Sent').catch(() => undefined);
    await c.append('INBOX', crudo(id, 'Domanda'), []);
    await c.append('INBOX', crudo(`${id}-altro`, 'Altro'), []);
    await c.append('Sent', crudo(`${id}-r`, 'Re: Domanda', id), ['\\Seen']);
    await c.append('Sent', crudo(`${id}-x`, 'Non c\'entra'), ['\\Seen']);
  });
  return id;
}
async function elenco(a: string, extra = '') {
  const t = Date.now();
  const r = await ctx.inject({ method: 'GET', url: `/api/messages?accountId=${a}&folder=INBOX${extra}`, headers: { ...H, cookie } });
  expect(r.statusCode, r.body).toBe(200);
  return { ...(JSON.parse(r.body) as ListResponse), ms: Date.now() - t };
}
const apri = (a: string, m: { uid: number; uidValidity: string }) => ctx.inject({ method: 'GET', url: `/api/message?${new URLSearchParams({ accountId: a, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`, headers: { ...H, cookie } });
const oggetti = (l: { subject: string }[]) => l.map((m) => m.subject).sort();
async function eventi() {
  const l: ServerEvent[] = [];
  const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
  ws.on('message', (d) => l.push(JSON.parse(String(d)) as ServerEvent));
  return { l, chiudi: () => ws.close(), fili: () => l.filter((e) => e.type === 'threads').length };
}
const finche = async (f: () => boolean, ms = 8000) => { for (const t = Date.now(); !f(); ) { if (Date.now() - t > ms) throw new Error('attesa finita'); await new Promise((r) => setTimeout(r, 30)); } };
const pausa = (ms: number) => new Promise((r) => setTimeout(r, ms));

beforeAll(async () => {
  passante = net.createServer((c) => {
    collegati++;
    const d = net.connect(gm.imapPort, gm.host);
    let quanti = 0;
    let tarda = false;
    d.on('data', (b) => {
      const s = b.toString('latin1');
      const n = /\* (\d+) EXISTS/.exec(s);
      if (n) quanti = Number(n[1]);
      c.write(modo.gmail ? Buffer.from(s.replace(/^(\* CAPABILITY [^\r]*)/m, '$1 X-GM-EXT-1'), 'latin1') : b);
    });
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const r = b.toString('latin1');
      comandi.push(r.trim());
      const tag = r.split(' ')[0];
      tarda ||= /LOGIN|AUTHENTICATE/.test(r) && r.includes('tarda@');
      if (tarda && modo.tarda) return void setTimeout(() => d.writable && d.write(b), modo.tarda);
      const f = /UID FETCH (\S+) \(UID X-GM-THRID\)/.exec(r);
      if (f) return void c.write(numeri(f[1]!).map((u) => `* ${u} FETCH (UID ${u} X-GM-THRID 1893456789012345678)\r\n`).join('') + `${tag} OK fatto\r\n`);
      if (/UID SEARCH .*X-GM-THRID/.test(r)) return void c.write(`* SEARCH ${Array.from({ length: quanti }, (_, i) => i + 1).join(' ')}\r\n${tag} OK fatto\r\n`);
      if (modo.segna && /UID STORE /.test(r)) return void setTimeout(() => d.writable && d.write(b), modo.segna);
      if (modo.outlook && /^\S+ FETCH \*/.test(r)) return void c.write(`${tag} BAD The specified message set is invalid.\r\n`);
      if (modo.sorda && /UID SEARCH .*(SUBJECT|TEXT) /.test(r)) return void c.write(`${tag} NO non so cercare\r\n`);
      if (/HEADER REFERENCES/.test(r)) {
        if (modo.rifiuta) return void c.write(`${tag} NO troppo complicato\r\n`);
        if (modo.attesa) return void setTimeout(() => d.writable && d.write(b), modo.attesa);
      }
      d.write(b);
    });
  });
  await new Promise<void>((ok) => passante.listen(0, '127.0.0.1', ok));
  porta = (passante.address() as AddressInfo).port;
  ctx = new Motore();
  await ctx.avvia();
  cookie = await ctx.entra();
});
afterAll(async () => {
  await ctx?.close();
  passante?.close();
});

describe('elenco svelto', () => {
  it('con un server lento l\'elenco arriva subito e le conversazioni dopo, una volta sola', async () => {
    modo.attesa = 2500;
    await riempi('lenta');
    const a = await casella('lenta');
    const e = await eventi();
    const primo = await elenco(a);
    expect(primo.ms).toBeLessThan(2000);
    expect(oggetti(primo.messages)).toEqual(['Altro', 'Domanda']);
    expect(primo.related).toEqual([]);
    // Meanwhile reading works: the search doesn't take up the reader's connection.
    const m = primo.messages[0]!;
    const t = Date.now();
    expect((await ctx.inject({ method: 'GET', url: `/api/message?${new URLSearchParams({ accountId: a, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`, headers: { ...H, cookie } })).statusCode).toBe(200);
    expect(Date.now() - t).toBeLessThan(1000);
    await finche(() => e.fili() > 0, 15_000);
    comandi = [];
    const secondo = await elenco(a);
    expect(oggetti(secondo.related)).toEqual(['Re: Domanda']);
    expect(secondo.ms).toBeLessThan(1500);
    // What was already searched isn't searched again, and without news the page isn't disturbed.
    await pausa(1200);
    expect(comandi.filter((c) => /HEADER/.test(c))).toEqual([]);
    expect(e.fili()).toBe(1);
    e.chiudi();
    modo.attesa = 0;
  });
  it('se il server rifiuta la ricerca l\'elenco c\'è lo stesso e non si insiste', async () => {
    modo.rifiuta = true;
    await riempi('rifiuta');
    const a = await casella('rifiuta');
    expect(oggetti((await elenco(a)).messages)).toEqual(['Altro', 'Domanda']);
    await pausa(300);
    comandi = [];
    expect((await elenco(a)).messages).toHaveLength(2);
    await pausa(300);
    expect(comandi.filter((c) => /HEADER REFERENCES/.test(c))).toEqual([]);
    modo.rifiuta = false;
  });
  it('se il server rifiuta di cercare lo si dice: non è "nessun risultato"', async () => {
    await riempi('sorda');
    const a = await casella('sorda');
    modo.sorda = true;
    const r = await elenco(a, '&q=Domanda');
    modo.sorda = false;
    expect(r.messages).toEqual([]);
    expect(r.errors).toMatchObject([{ accountId: a }]);
    expect(oggetti((await elenco(a, '&q=Domanda')).messages)).toEqual(['Domanda']);
    expect((await elenco(a, '&q=inesistente')).errors).toEqual([]);
  });
  it('su Gmail usa il numero della conversazione e non cerca mai nelle intestazioni', async () => {
    modo.gmail = true;
    await riempi('gmail');
    comandi = [];
    const a = await casella('gmail');
    const r = await elenco(a);
    expect(oggetti(r.related)).toEqual(['Re: Domanda']);
    expect(comandi.some((c) => /X-GM-THRID 1893456789012345678/.test(c))).toBe(true);
    expect(comandi.filter((c) => /HEADER (REFERENCES|IN-REPLY-TO|MESSAGE-ID)/.test(c))).toEqual([]);
    modo.gmail = false;
  });
  it('"segna tutto come letto" non blocca chi legge e finisce da solo anche se ci mette tanto', async () => {
    await riempi('tanti');
    const a = await casella('tanti');
    const { messages } = await elenco(a);
    const e = await eventi();
    await pausa(3000);
    modo.segna = 10_000;
    const t = Date.now();
    const segna = ctx.inject({ method: 'POST', url: '/api/folders/read', headers: { ...H, cookie }, payload: JSON.stringify({ accountId: a, folder: 'INBOX' }) });
    await finche(() => comandi.some((c) => /UID STORE /.test(c)));
    // Meanwhile lists and messages don't wait for it.
    expect((await elenco(a)).ms).toBeLessThan(2000);
    const t2 = Date.now();
    expect((await apri(a, messages[0]!)).statusCode).toBe(200);
    expect(Date.now() - t2).toBeLessThan(1000);
    expect(JSON.parse((await segna).body)).toEqual({ marked: [], errors: [], pending: true });
    expect(Date.now() - t).toBeLessThan(9900);
    const finito = () => e.l.filter((x) => x.type === 'readAll');
    expect(finito()).toEqual([]);
    await finche(() => finito().length > 0, 15_000);
    modo.segna = 0;
    expect(finito()).toEqual([{ type: 'readAll', marked: 2, errors: [] }]);
    expect((await elenco(a)).messages.map((m) => m.seen)).toEqual([true, true]);
    e.chiudi();
  }, 40_000);
  it('i messaggi che di solito si aprono sono già scaricati, con i segni giusti, e spariscono se eliminati', async () => {
    await riempi('prevista');
    const a = await casella('prevista');
    await elenco(a);
    comandi = [];
    const e = await eventi();
    await finche(() => comandi.some((c) => /INTERNALDATE BODY\.PEEK\[\]\)/.test(c)), 15_000);
    await pausa(1500);
    const { messages } = await elenco(a);
    const m = messages.find((x) => x.subject === 'Altro')!;
    comandi = [];
    const r = await apri(a, m);
    expect(JSON.parse(r.body)).toMatchObject({ subject: 'Altro', text: expect.stringContaining('ciao'), seen: false, flagged: false });
    expect(comandi.filter((c) => new RegExp(`UID FETCH ${m.uid} `).test(c))).toEqual([]);
    // Downloading ahead doesn't mark as read; our own actions show at once.
    const azione = (action: unknown) => ctx.inject({ method: 'POST', url: '/api/messages/actions', headers: { ...H, cookie }, payload: JSON.stringify({ messages: [{ accountId: a, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity }], action }) });
    await azione({ type: 'seen', value: true });
    await azione({ type: 'flagged', value: true });
    expect(JSON.parse((await apri(a, m)).body)).toMatchObject({ seen: true, flagged: true });
    // What was opened is counted once, as fingerprints.
    expect(ctx.righe("SELECT opened FROM habit_messages")).toContainEqual({ opened: 1 });
    expect(ctx.righe("SELECT word FROM habit_words").map((x) => Buffer.from(x.word as Uint8Array).toString('latin1')).join()).not.toMatch(/altro|example/i);
    // Another user can't get at it.
    const mio = cookie;
    cookie = await ctx.entra('curioso');
    expect((await apri(a, m)).statusCode).toBe(404);
    cookie = mio;
    await conImap('prevista', async (c) => { await c.mailboxOpen('INBOX'); await c.messageDelete(String(m.uid), { uid: true }); });
    await elenco(a);
    await finche(() => comandi.length > 0);
    await pausa(3000);
    expect((await apri(a, m)).statusCode).toBe(404);
    e.chiudi();
  }, 40_000);
  it('Outlook rifiuta "FETCH *": conversazioni e posta nuova funzionano lo stesso', async () => {
    const mio = cookie;
    cookie = await ctx.entra('outlook');
    modo.outlook = true;
    const id = await riempi('outlook');
    const a = await casella('outlook');
    expect(oggetti((await elenco(a)).related)).toEqual(['Re: Domanda']);
    // The phone app: new mail is looked at only if there's someone to tell.
    const c = new AbortController();
    await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications`, { headers: { cookie, 'x-posta': '1' }, signal: c.signal });
    const e = await eventi();
    await pausa(1500);
    const prima = e.l.length;
    await conImap('outlook', (i) => i.append('INBOX', crudo(`${id}-n`, 'Nuova'), []));
    await finche(() => e.l.length > prima);
    await pausa(500);
    expect(ctx.diario.split('\n').filter((r) => r.includes(a) && /sorveglianza interrotta|conversazioni non completate/.test(r))).toEqual([]);
    c.abort();
    e.chiudi();
    modo.outlook = false;
    cookie = mio;
  });
  it('la seconda apertura è immediata, segue le azioni e non esce dal suo utente', async () => {
    await riempi('pronta');
    const a = await casella('pronta');
    // The first time there's nothing to remember: the answer is already the real one.
    const vero = await elenco(a, '&quick=1');
    expect(vero.stale).toBeUndefined();
    const prima = collegati;
    comandi = [];
    const q = await elenco(a, '&quick=1');
    expect(q.stale).toBe(true);
    expect(q.ms).toBeLessThan(300);
    expect([oggetti(q.messages), oggetti(q.related)]).toEqual([['Altro', 'Domanda'], ['Re: Domanda']]);
    expect(comandi).toEqual([]);
    expect(collegati).toBe(prima);
    // The first time a search asks the mail server; made again, what it found last time comes at once.
    expect((await elenco(a, '&quick=1&q=Domanda')).stale).toBeUndefined();
    await new Promise((r) => setTimeout(r, 300));
    comandi = [];
    const c = await elenco(a, '&quick=1&q=Domanda');
    expect([c.stale, oggetti(c.messages), comandi]).toEqual([true, ['Domanda'], []]);
    // Without `quick`, or with another page size, memory has no part.
    for (const x of ['&q=Domanda', '&quick=1&limit=1']) expect((await elenco(a, x)).stale, x).toBeUndefined();
    const [d, x] = [q.messages.find((m) => m.subject === 'Domanda')!, q.messages.find((m) => m.subject === 'Altro')!];
    const azione = (m: typeof d, action: unknown) => ctx.inject({ method: 'POST', url: '/api/messages/actions', headers: { ...H, cookie }, payload: JSON.stringify({ messages: [{ accountId: a, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity }], action }) });
    expect((await azione(d, { type: 'seen', value: true })).statusCode).toBe(200);
    expect((await azione(x, { type: 'archive' })).statusCode).toBe(200);
    const dopo = await elenco(a, '&quick=1');
    expect(dopo.stale).toBe(true);
    expect(dopo.messages.map((m) => [m.subject, m.seen])).toEqual([['Domanda', true]]);
    const altro = await ctx.entra('estraneo');
    expect((await ctx.inject({ method: 'GET', url: `/api/messages?accountId=${a}&folder=INBOX&quick=1`, headers: { ...H, cookie: altro } })).statusCode).toBe(404);
    expect((await ctx.inject({ method: 'GET', url: `/api/messages?accountId=${a}&folder=INBOX&quick=1&q=Domanda`, headers: { ...H, cookie: altro } })).statusCode).toBe(404);
    // Once the mailbox is removed, nothing stays in memory either.
    expect((await ctx.inject({ method: 'DELETE', url: `/api/accounts/${a}`, headers: { ...H, cookie } })).statusCode).toBe(200);
    expect((await ctx.inject({ method: 'GET', url: `/api/messages?accountId=${a}&folder=INBOX&quick=1`, headers: { ...H, cookie } })).statusCode).toBe(404);
  });
  it('con l\'app chiusa l\'elenco si prepara da solo quando arriva posta', async () => {
    const id = await riempi('chiusa');
    const solo = await ctx.entra('solo');
    const mio = cookie;
    cookie = solo;
    const a = await casella('chiusa');
    const c = new AbortController();
    // The phone app: gets alerts but isn't an open page.
    const app = fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications`, { headers: { cookie: solo, 'x-posta': '1' }, signal: c.signal });
    await app;
    await pausa(3500);
    const r = await elenco(a, '&quick=1');
    expect(r.stale).toBe(true);
    await conImap('chiusa', (i) => i.append('INBOX', crudo(`${id}-n`, 'Nuova'), []));
    let ok = false;
    for (let n = 0; n < 40 && !ok; n++) { await pausa(300); ok = oggetti((await elenco(a, '&quick=1')).messages).includes('Nuova'); }
    expect(ok).toBe(true);
    c.abort();
    cookie = mio;
  });
  it('anche "Da leggere" e le altre cartelle sono pronte prima di aprirle', async () => {
    const id = await riempi('filtri');
    const mio = cookie;
    cookie = await ctx.entra('filtri');
    const a = await casella('filtri');
    // As soon as it's connected, the server prepares them on its own.
    const leggere = async () => elenco(a, '&quick=1&unread=1');
    let r = await leggere();
    for (let n = 0; n < 40 && !r.stale; n++) { await pausa(300); r = await leggere(); }
    expect(r.stale).toBe(true);
    expect(r.messages.every((m) => !m.seen)).toBe(true);
    // New mail is watched only while someone is connected.
    const pagina = await eventi();
    // The first event may have gone out before the page connected: then the pause is enough.
    await finche(() => pagina.l.length > 0).catch(() => undefined);
    await conImap('filtri', (i) => i.append('INBOX', crudo(`${id}-u`, 'Mai letta'), []));
    let m = undefined as (typeof r.messages)[number] | undefined;
    for (let n = 0; n < 40 && !m; n++) { await pausa(300); m = (await leggere()).messages.find((x) => x.subject === 'Mai letta'); }
    expect(m).toBeTruthy();
    // As soon as it's read it leaves, without waiting for the list to be redone.
    expect((await ctx.inject({ method: 'POST', url: '/api/messages/actions', headers: { ...H, cookie }, payload: JSON.stringify({ messages: [{ accountId: a, folder: 'INBOX', uid: m!.uid, uidValidity: m!.uidValidity }], action: { type: 'seen', value: true } }) })).statusCode).toBe(200);
    expect(oggetti((await leggere()).messages)).not.toContain('Mai letta');
    pagina.chiudi();
    cookie = mio;
  });
  it('una casella lenta non trattiene le altre: i suoi messaggi arrivano con la pagina dopo, tutti e una volta sola', async () => {
    const mio = cookie;
    cookie = await ctx.entra('due');
    for (const n of ['svelta', 'tarda']) await conImap(n, async (c) => { for (let i = 0; i < 4; i++) await c.append('INBOX', crudo(`${n}-${i}`, `${n} ${i}`), []); });
    const svelta = await casella('svelta');
    const tarda = await casella('tarda');
    const unito = async (extra: string) => {
      const t = Date.now();
      const r = await ctx.inject({ method: 'GET', url: `/api/messages?${extra}`, headers: { ...H, cookie } });
      expect(r.statusCode, r.body).toBe(200);
      return { ...(JSON.parse(r.body) as ListResponse), ms: Date.now() - t };
    };
    modo.tarda = 1200;
    const uno = await unito('fast=1&limit=5');
    expect(uno.pending).toEqual([tarda]);
    expect(uno.errors).toEqual([]);
    expect(uno.ms).toBeLessThan(4000);
    expect(uno.messages.map((m) => m.accountId)).toEqual(Array(4).fill(svelta));
    // An incomplete list isn't the one to find again at the next opening.
    expect((await unito('quick=1&fast=1&limit=5')).stale).toBeUndefined();
    const pagine = [uno];
    while (pagine.at(-1)!.cursor) pagine.push(await unito(`fast=1&limit=5&cursor=${pagine.at(-1)!.cursor}`));
    expect(pagine[1]!.pending).toEqual([]);
    expect(pagine.some((p) => p.reset)).toBe(false);
    const tutti = pagine.flatMap((p) => p.messages.map((m) => m.subject));
    expect(tutti.sort()).toEqual(['svelta', 'tarda'].flatMap((n) => [0, 1, 2, 3].map((i) => `${n} ${i}`)));
    // Those not in a hurry (refreshes, assistants) wait for all of them.
    const intero = await unito('limit=50');
    expect(intero.pending).toEqual([]);
    expect(intero.messages).toHaveLength(8);
    modo.tarda = 0;
    expect(ctx.diario).toMatch(/casella lenta/);
    cookie = mio;
  }, 90_000);
  it('la pagina dopo è già letta quando ci si arriva, e una ricerca non la prepara', async () => {
    const mio = cookie;
    cookie = await ctx.entra('avanti');
    await conImap('avanti', async (c) => { for (let i = 0; i < 9; i++) await c.append('INBOX', crudo(`avanti-${i}`, `avanti ${i}`), []); });
    const a = await casella('avanti');
    // What reads the rows of the messages, not just their numbers.
    const righe = () => comandi.filter((c) => /UID FETCH .*BODYSTRUCTURE/.test(c)).length;
    const uno = await elenco(a, '&limit=3');
    await pausa(1500);
    comandi = [];
    const due = await elenco(a, `&limit=3&cursor=${uno.cursor}`);
    expect(due.messages).toHaveLength(3);
    expect(comandi.filter((c) => /UID FETCH .*BODYSTRUCTURE|HEADER (REFERENCES|IN-REPLY-TO|MESSAGE-ID)/.test(c))).toEqual([]);
    // Now the third one is being prepared; the same page asked again doesn't prepare it twice.
    await finche(() => righe() > 0);
    await pausa(800);
    comandi = [];
    await elenco(a, `&limit=3&cursor=${uno.cursor}`);
    await pausa(500);
    expect(comandi.filter((c) => /UID FETCH .*BODYSTRUCTURE/.test(c))).toEqual([]);
    const tre = await elenco(a, `&limit=3&cursor=${due.cursor}`);
    expect(new Set([uno, due, tre].flatMap((p) => p.messages.map((m) => m.subject))).size).toBe(9);
    cookie = mio;
  });
  it('richieste uguali in fila diventano una sola, e intanto un messaggio si apre senza aspettarle', async () => {
    const mio = cookie;
    cookie = await ctx.entra('tre');
    await riempi('tarda');
    const a = await casella('tarda');
    const m = (await elenco(a)).messages[0]!;
    const apri = `/api/message?${new URLSearchParams({ accountId: a, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`;
    expect((await ctx.inject({ method: 'GET', url: apri, headers: { ...H, cookie } })).statusCode).toBe(200);
    await pausa(1500);
    modo.tarda = 700;
    comandi = [];
    // Several devices and several refreshes together: one read running, only one queued.
    const tutte = Promise.all(Array.from({ length: 8 }, () => elenco(a)));
    await pausa(100);
    const t = Date.now();
    const cartelle = ctx.inject({ method: 'GET', url: '/api/folders', headers: { ...H, cookie } });
    expect((await ctx.inject({ method: 'GET', url: apri, headers: { ...H, cookie } })).statusCode).toBe(200);
    const aperto = Date.now() - t;
    const l = await tutte;
    expect((await cartelle).statusCode).toBe(200);
    modo.tarda = 0;
    for (const x of l) expect(oggetti(x.messages)).toEqual(oggetti(l[0]!.messages));
    expect(comandi.filter((c) => /UID FLAGS INTERNALDATE\)/.test(c)).length).toBeLessThanOrEqual(2);
    expect(aperto).toBeLessThan(5000);
    cookie = mio;
  }, 60_000);
});
