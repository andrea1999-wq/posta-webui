import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it, vi } from 'vitest';
import type { AccountView, ListResponse, MessageDetail, SubscriptionSender, SubscriptionsResponse, UndoInfo } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** The subscriptions page, against a real IMAP server: two mailboxes, lists, normal mail. */
const gm = inject('greenmail');
const UNA = 'iscritta@example.com';
const DUE = 'iscritta2@example.com';
const UN_CLIC = 'List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n';
let ctx: Motore;
let cookie = '';
const id: Record<string, string> = {};

async function api<T>(method: 'GET' | 'POST', url: string, body?: unknown, c = cookie): Promise<{ status: number; json: T }> {
  const res = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body ? { 'content-type': 'application/json' } : {}) }, payload: body ? JSON.stringify(body) : undefined });
  return { status: res.statusCode, json: JSON.parse(res.body) as T };
}
let n = 0;
/** Days of two months ago: senders silent for a year aren't listed. */
const oggi = new Date();
const quel = (giorno: number, anniFa = 0) => new Date(Date.UTC(oggi.getUTCFullYear() - anniFa, oggi.getUTCMonth() - 2, giorno, 9));
async function metti(casella: string, l: { da: string; h?: string; giorno: number; /** Years ago it was written. */ anni?: number; /** Years ago it reached this mailbox, if different. */ copiata?: number; /** Written this many days from now. */ fra?: number }[]) {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: casella, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  await c.mailboxCreate('Trash').catch(() => {});
  for (const m of l) {
    const quando = m.fra !== undefined ? new Date(Date.now() + m.fra * 86_400_000) : quel(m.giorno, m.anni);
    await c.append('INBOX', Buffer.from(`${m.h ?? ''}From: ${m.da}\r\nTo: ${casella}\r\nSubject: Prova ${++n}\r\nDate: ${quando.toUTCString()}\r\nMessage-ID: <iscrizioni-${n}@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nciao\r\n`), [], m.fra !== undefined ? quando : quel(m.giorno, m.copiata ?? m.anni));
  }
  await c.logout();
}
/** Like the page: asks again until the reading is finished. */
async function leggi(): Promise<SubscriptionsResponse> {
  for (let i = 0; i < 40; i++) {
    const r = (await api<SubscriptionsResponse>('GET', '/api/subscriptions')).json;
    if (!r.mailboxes.some((m) => m.scanning)) return r;
    await new Promise((f) => setTimeout(f, 50));
  }
  throw new Error('la lettura non finisce');
}
const trova = (r: SubscriptionsResponse, address: string, casella = UNA): SubscriptionSender | undefined => r.senders.find((s) => s.address === address && s.accountId === id[casella]);
const inArrivo = async (casella: string) => (await api<ListResponse>('GET', `/api/messages?accountId=${id[casella]}&folder=INBOX&limit=200`)).json.messages;

beforeAll(async () => {
  ctx = new Motore();
  await ctx.avvia();
  cookie = await ctx.entra('iscritta');
  await metti(UNA, [
    { da: 'Negozio <News@negozio.example>', giorno: 1, h: `List-Unsubscribe: <https://negozio.example/vecchio>\r\n${UN_CLIC}` },
    { da: 'Negozio <news@negozio.example>', giorno: 5, h: `List-Unsubscribe: <https://negozio.example/nuovo>\r\n${UN_CLIC}` },
    { da: 'Giornale <giornale@stampa.example>', giorno: 7, h: 'List-Unsubscribe: <mailto:via@stampa.example?subject=via>\r\n' },
    { da: 'Giornale <giornale@stampa.example>', giorno: 8 },
    { da: 'newsletter@muta.example', giorno: 9 },
    { da: 'Finto <finto@banca.example>', giorno: 10, h: `Authentication-Results: mx.example.com; dmarc=fail header.from=banca.example\r\nList-Unsubscribe: <https://banca.example/via>\r\n${UN_CLIC}` },
    { da: 'Anna <anna@example.com>', giorno: 11 },
    { da: 'Domini <updates@m.domini.example>', giorno: 13, h: `List-Unsubscribe: <https://domini.example/via>\r\nList-Id: <1.domini.example>\r\nPrecedence: bulk\r\n${UN_CLIC}` },
    { da: 'Conto <help@acct.negozio.example>', giorno: 12, h: `List-Unsubscribe: <https://negozio.example/conto>\r\n${UN_CLIC}` },
  ]);
  await metti(DUE, [
    { da: 'Vecchia <news@vecchia.example>', giorno: 1, anni: 6 },
    { da: 'Copiata <news@copiata.example>', giorno: 1, anni: 6, copiata: 0 },
    { da: 'Fedele <news@fedele.example>', giorno: 1, anni: 6 },
    { da: 'Fedele <news@fedele.example>', giorno: 3 },
    { da: 'Negozio <news@negozio.example>', giorno: 2, h: `List-Unsubscribe: <https://negozio.example/due>\r\n${UN_CLIC}` },
  ]);
  for (const e of [UNA, DUE]) {
    const r = await api<AccountView>('POST', '/api/accounts', {
      name: e, email: e, displayName: e, color: '#3b82f6', appendSent: true,
      imap: { host: gm.host, port: gm.imapPort, tls: 'none', user: e, password: 'x' }, smtp: { host: gm.host, port: gm.smtpPort, tls: 'none', user: e, password: 'x' },
    });
    expect(r.status, JSON.stringify(r.json)).toBeLessThan(300);
    id[e] = r.json.id;
  }
});
afterAll(() => ctx.close());

describe('iscrizioni', () => {
  it('elenca i mittenti di liste di tutte le caselle, con quante mail e l\'ultima', async () => {
    const r = await leggi();
    expect(r.mailboxes).toHaveLength(2);
    for (const m of r.mailboxes) expect(m).toMatchObject({ complete: true, limited: false, error: null, scanned: m.total });
    expect(trova(r, 'news@negozio.example')).toMatchObject({ name: 'Negozio', count: 2, last: quel(5).toISOString(), unsubscribe: { kind: 'clic', host: 'negozio.example' }, unsubscribedAt: null });
    expect(trova(r, 'news@negozio.example', DUE)).toMatchObject({ count: 1 });
    expect(trova(r, 'giornale@stampa.example')).toMatchObject({ count: 1, unsubscribe: { kind: 'mail', mailto: 'mailto:via@stampa.example?subject=via' } });
    expect(trova(r, 'newsletter@muta.example')).toMatchObject({ count: 1, unsubscribe: null, message: null });
    expect(trova(r, 'finto@banca.example')?.unsubscribe ?? null).toBeNull();
    expect(trova(r, 'anna@example.com')).toBeUndefined();
    expect(r.senders[0]).toMatchObject({ address: 'news@negozio.example', accountId: id[UNA] });
    // The page doesn't need the address the server would write to.
    expect(JSON.stringify(r)).not.toContain('negozio.example/nuovo');
  });
  it('guarda solo gli ultimi tre mesi: chi non scrive da allora non c\'è, e le mail vecchie non si contano', async () => {
    const r = await leggi();
    expect(trova(r, 'news@vecchia.example', DUE)).toBeUndefined();
    // Copied here recently, but written years ago.
    expect(trova(r, 'news@copiata.example', DUE)).toBeUndefined();
    expect(trova(r, 'news@fedele.example', DUE)).toMatchObject({ count: 1, last: quel(3).toISOString() });
  });
  it('la posta sul proprio account non è una newsletter, anche se dice come disiscriversi', async () => {
    expect(trova(await leggi(), 'help@acct.negozio.example')).toBeUndefined();
    const vista = async (address: string) => {
      const m = (await inArrivo(UNA)).find((x) => x.from[0]!.address === address)!;
      const d = await api<MessageDetail>('GET', `/api/message?accountId=${m.accountId}&folder=INBOX&uid=${m.uid}&uidValidity=${m.uidValidity}`);
      expect(d.status).toBe(200);
      return { category: m.category, unsubscribe: d.json.unsubscribe?.kind };
    };
    expect(await vista('help@acct.negozio.example')).toEqual({ category: 'notification', unsubscribe: undefined });
    expect(await vista('updates@m.domini.example')).toEqual({ category: 'notification', unsubscribe: undefined });
    expect(trova(await leggi(), 'updates@m.domini.example')).toBeUndefined();
    expect(await vista('news@negozio.example')).toEqual({ category: 'newsletter', unsubscribe: 'clic' });
  });
  it('l\'ultima parola sul mittente è di chi legge, in tutte e due le direzioni', async () => {
    const metti = async (address: string, category: string | null) => expect((await api('POST', '/api/categories', { address, category })).status).toBe(200);
    await metti('giornale@stampa.example', 'notification');
    await metti('updates@m.domini.example', 'newsletter');
    const r = await leggi();
    expect(trova(r, 'giornale@stampa.example')).toBeUndefined();
    expect(trova(r, 'updates@m.domini.example')).toMatchObject({ count: 1, unsubscribe: { kind: 'clic' } });
    // What is no longer a list isn't thrown away with the lists either.
    expect((await api<{ moved: number }>('POST', '/api/subscriptions/trash', { accountId: id[UNA], address: 'giornale@stampa.example' })).json.moved ?? 0).toBe(0);
    await metti('giornale@stampa.example', null);
    await metti('updates@m.domini.example', null);
    expect(trova(await leggi(), 'giornale@stampa.example')).toMatchObject({ count: 1 });
  });
  it('disiscrive con il messaggio più recente e lo toglie dall\'elenco, solo per quella casella', async () => {
    const s = trova(await leggi(), 'news@negozio.example')!;
    expect((await api('POST', '/api/message/unsubscribe', s.message)).status).toBe(200);
    expect(ctx.disdette.map((d) => d.url)).toEqual(['https://negozio.example/nuovo']);
    const r = await leggi();
    expect(trova(r, 'news@negozio.example')).toBeUndefined();
    expect(trova(r, 'news@negozio.example', DUE)!.unsubscribedAt).toBeNull();
  });
  it('se scrive ancora dopo qualche giorno torna nell\'elenco, con la data della richiesta', async () => {
    // Someone has the page open: the server watches the mailboxes.
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    // Mail dates have no milliseconds: the next second is surely after the request.
    await new Promise((f) => setTimeout(f, 1500));
    // What was already leaving doesn't bring it back.
    await metti(UNA, [{ da: 'Negozio <news@negozio.example>', giorno: 0, fra: 0 }, { da: 'Spia <spia@liste.example>', giorno: 0, fra: 0, h: 'List-Unsubscribe: <https://liste.example/via>\r\n' }]);
    await vi.waitFor(async () => expect(trova(await leggi(), 'spia@liste.example')).toBeDefined(), { timeout: 20_000, interval: 500 });
    expect(trova(await leggi(), 'news@negozio.example')).toBeUndefined();
    await metti(UNA, [{ da: 'Negozio <news@negozio.example>', giorno: 0, fra: 4, h: `List-Unsubscribe: <https://negozio.example/ancora>\r\n${UN_CLIC}` }]);
    const s = await vi.waitFor(async () => { const x = trova(await leggi(), 'news@negozio.example'); expect(x).toBeDefined(); return x!; }, { timeout: 20_000, interval: 500 });
    ws.close();
    expect(s).toMatchObject({ count: 4, unsubscribe: { kind: 'clic' } });
    expect(Date.now() - Date.parse(s.unsubscribedAt!)).toBeLessThan(120_000);
  }, 60_000);
  it('sposta nel cestino solo la posta di lista di quel mittente, e si annulla', async () => {
    const prima = (await inArrivo(UNA)).length;
    const r = await api<{ undo: UndoInfo[]; moved: number; remaining: number }>('POST', '/api/subscriptions/trash', { accountId: id[UNA], address: 'giornale@stampa.example' });
    expect(r.json).toMatchObject({ moved: 1, remaining: 0 });
    let resto = await inArrivo(UNA);
    expect(resto).toHaveLength(prima - 1);
    // Their other mail, without list headers, is still there.
    expect(resto.filter((m) => m.from[0]!.address === 'giornale@stampa.example')).toHaveLength(1);
    expect(trova(await leggi(), 'giornale@stampa.example')).toBeUndefined();
    for (const u of r.json.undo) {
      const a = await api('POST', '/api/messages/actions', { messages: u.uids.map((uid) => ({ accountId: u.accountId, folder: u.folder, uid, uidValidity: u.uidValidity })), action: { type: 'move', destination: u.restoreTo } });
      expect(a.status).toBe(200);
    }
    resto = await inArrivo(UNA);
    expect(resto).toHaveLength(prima);
    // Back in the inbox: it reappears right away, without waiting.
    expect(trova(await leggi(), 'giornale@stampa.example')).toMatchObject({ count: 1 });
  });
  it('la disiscrizione che parte per mail toglie il mittente come quella con un clic, e le sue mail restano', async () => {
    const manda = async (to: string, subject: string) => {
      const form = new FormData();
      form.set('payload', JSON.stringify({ accountId: id[UNA], to, cc: '', bcc: '', subject, html: '<p>via</p>', inReplyTo: null, references: [], forwardFrom: null, replaceDraft: null, answering: null, undoSeconds: 0 }));
      const q = new Response(form);
      const res = await ctx.inject({ method: 'POST', url: '/api/send', headers: { cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! }, payload: Buffer.from(await q.arrayBuffer()) });
      expect(res.statusCode, res.body).toBe(200);
    };
    const quante = async () => (await inArrivo(UNA)).filter((m) => m.from[0]!.address === 'giornale@stampa.example').length;
    const prima = await quante();
    await manda('via@stampa.example', 'Una domanda');
    expect(trova(await leggi(), 'giornale@stampa.example')).toBeDefined();
    await manda('via@stampa.example', 'via');
    expect(trova(await leggi(), 'giornale@stampa.example')).toBeUndefined();
    expect(await quante()).toBe(prima);
  });
  it('un altro utente non vede né tocca queste caselle', async () => {
    const altro = await ctx.entra('estranea');
    expect((await api<SubscriptionsResponse>('GET', '/api/subscriptions', undefined, altro)).json).toEqual({ senders: [], mailboxes: [] });
    expect((await api('POST', '/api/subscriptions/trash', { accountId: id[UNA], address: 'news@negozio.example' }, altro)).status).toBe(404);
  });
  it('prima di aver letto tutta la casella non butta niente', async () => {
    await ctx.ferma();
    await ctx.avvia();
    const r = await api<{ error: string }>('POST', '/api/subscriptions/trash', { accountId: id[UNA], address: 'news@negozio.example' });
    expect(r.status).toBe(400);
    expect(r.json.error).toContain('ancora leggendo');
  });
  it('le caselle si leggono da sole, senza aprire la pagina, che poi risponde subito', async () => {
    // Throwing away doesn't start a reading: it only works once the background one has finished.
    const pronta = async (e: string) => (await api('POST', '/api/subscriptions/trash', { accountId: id[e], address: 'nessuno@example.com' })).status === 200;
    const fino = Date.now() + 40_000;
    while (!((await pronta(UNA)) && (await pronta(DUE)))) {
      if (Date.now() > fino) throw new Error('nessuno ha letto le caselle');
      await new Promise((f) => setTimeout(f, 500));
    }
    const r = (await api<SubscriptionsResponse>('GET', '/api/subscriptions')).json;
    expect(r.mailboxes.map((m) => [m.complete, m.scanning])).toEqual([[true, false], [true, false]]);
    expect(trova(r, 'news@negozio.example')).toMatchObject({ count: 4 });
  }, 60_000);
});
