import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { MessageDetail, MessageSummary, Reads, TrackedMessage } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** Knowing whether a sent message was opened: only if asked, and without counting the writer. */
const gm = inject('greenmail');
const [IDA, TEO] = ['ida@example.com', 'teo@example.com'];
const BROWSER = 'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0';
let ctx: Motore;
let cookie = '';
let ida = '';
let teo = '';

async function api<T>(method: string, url: string, body?: unknown, c = cookie): Promise<T> {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', 'content-type': 'application/json' }, payload: body === undefined ? undefined : JSON.stringify(body) });
  expect(r.statusCode, r.body).toBe(200);
  return JSON.parse(r.body) as T;
}
const casella = async (email: string) => {
  const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: email, password: `password-di-${email}` });
  return (await api<{ id: string }>('POST', '/api/accounts', { name: email, displayName: '', email, color: '#112233', imap: s(gm.imapPort), smtp: s(gm.smtpPort), appendSent: true })).id;
};
async function invia(subject: string, extra: object = {}) {
  const f = new FormData();
  f.append('payload', JSON.stringify({ accountId: ida, to: TEO, cc: '', bcc: '', subject, html: `<p>${subject}</p>`, inReplyTo: null, references: [], forwardFrom: null, replaceDraft: null, answering: null, ...extra }));
  const q = new Request('http://x/', { method: 'POST', body: f });
  const r = await ctx.inject({ method: 'POST', url: '/api/send', headers: { cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! }, payload: Buffer.from(await q.arrayBuffer()) });
  expect(r.statusCode, r.body).toBe(200);
  return JSON.parse(r.body) as { messageId: string; queued?: { id: string } };
}
const trova = async (accountId: string, folder: string, subject: string) => (await api<{ messages: MessageSummary[] }>('GET', `/api/messages?accountId=${accountId}&folder=${folder}`)).messages.find((m) => m.subject === subject)!;
const apri = (m: { accountId: string; folder: string; uid: number; uidValidity: string }, c = cookie) =>
  api<MessageDetail>('GET', `/api/message?accountId=${m.accountId}&folder=${m.folder}&uid=${m.uid}&uidValidity=${m.uidValidity}&remote=1`, undefined, c);
/** The image address, as the recipient gets it. */
async function immagine(subject: string) {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: TEO, pass: 'x' }, logger: false });
  await c.connect();
  await c.mailboxOpen('INBOX');
  const m = (await c.fetchAll('1:*', { source: true, envelope: true })).find((x) => x.envelope!.subject === subject)!;
  await c.logout();
  const crudo = m.source!.toString();
  const piano = crudo.replace(/=\r\n/g, '').replace(/=3D/g, '=') + [...crudo.matchAll(/base64\r\n(?:[^\r\n]+\r\n)*\r\n([A-Za-z0-9+/=\r\n]+)/g)].map((x) => Buffer.from(x[1]!, 'base64').toString()).join('');
  return /src="http:\/\/localhost:\d+(\/i\/[\w-]{22}\.gif)"/.exec(piano)?.[1];
}
/** As if it had left an hour ago: right after, whoever asks is a filter. */
const passaUnOra = () => ctx.scrivi('UPDATE tracked SET left_at = left_at - 3600000');
const chiedi = (url: string, ua?: string, method = 'GET') => ctx.inject({ method, url, headers: { 'user-agent': ua ?? BROWSER, 'sec-fetch-site': 'cross-site' } });

beforeAll(async () => {
  ctx = new Motore();
  await ctx.avvia();
  cookie = await ctx.entra();
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: IDA, pass: 'x' }, logger: false });
  await c.connect();
  for (const f of ['Sent', 'Drafts', 'Trash']) await c.mailboxCreate(f).catch(() => undefined);
  await c.logout();
  ida = await casella(IDA);
  teo = await casella(TEO);
});
afterAll(() => ctx.close());

describe('aperture dei messaggi spediti', () => {
  it('senza chiederlo non c’è nessuna immagine', async () => {
    await invia('Semplice');
    expect(await immagine('Semplice')).toBeUndefined();
    const m = await trova(ida, 'Sent', 'Semplice');
    expect(m.reads).toBeUndefined();
    expect((await apri(m)).reads).toBeUndefined();
    expect((await api<{ preferences: { trackOpens: boolean } }>('GET', '/api/me')).preferences.trackOpens).toBe(false);
  });

  it('conta le aperture del destinatario, avvisa la pagina aperta e non conserva chi è stato', async () => {
    await invia('Seguito', { track: true });
    const url = (await immagine('Seguito'))!;
    expect(url).toBeTruthy();
    const niente: Reads = { opens: 0, first: null, last: null, auto: false };
    const m = await trova(ida, 'Sent', 'Seguito');
    expect(m.reads).toEqual(niente);

    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    const avviso = new Promise<Record<string, unknown>>((ok) => ws.on('message', (d) => { const e = JSON.parse(String(d)); if (e.type === 'reads') ok(e); }));
    // Whoever downloads images automatically isn't a reader, nor is whoever only checks whether the address exists.
    await chiedi(url, BROWSER, 'HEAD');
    expect((await apri(m)).reads).toEqual(niente);
    await chiedi(url, 'Mozilla/5.0');
    expect((await apri(m)).reads).toEqual({ ...niente, auto: true });
    expect(await avviso).toMatchObject({ accountId: ida, messageId: m.messageId, reads: { opens: 0, auto: true } });
    ws.close();

    // Just delivered: the checks of whoever receives it, even if they call themselves a browser.
    await chiedi(url);
    expect((await apri(m)).reads).toEqual({ ...niente, auto: true });
    passaUnOra();
    const r = await chiedi(url);
    expect(r.statusCode).toBe(200);
    expect(r.headers).toMatchObject({ 'content-type': 'image/gif', 'cache-control': 'private, no-store, max-age=0', 'cross-origin-resource-policy': 'cross-origin' });
    await chiedi(url);
    const letto = (await trova(ida, 'Sent', 'Seguito')).reads!;
    expect(letto).toMatchObject({ opens: 1, auto: true });
    expect(Math.abs(Date.now() - Date.parse(letto.first!))).toBeLessThan(60_000);
    expect(JSON.stringify(ctx.righe('SELECT * FROM tracked'))).not.toMatch(/127\.0\.0\.1|Firefox/);
  });

  it('chi segue l’esca è un programma: la sua apertura non conta', async () => {
    await invia('Esca', { track: true });
    passaUnOra();
    const url = (await immagine('Esca'))!;
    const letture = async () => (await trova(ida, 'Sent', 'Esca')).reads!;
    await chiedi(url);
    expect(await letture()).toMatchObject({ opens: 1, auto: false });
    const r = await chiedi(url.replace('.gif', '.htm'));
    expect([r.statusCode, r.rawPayload.length]).toEqual([204, 0]);
    expect(await letture()).toEqual({ opens: 0, first: null, last: null, auto: true });
    await chiedi(url);
    expect((await letture()).opens).toBe(0);
    await ctx.scrivi("UPDATE tracked SET trap_at = 1");
    await chiedi(url);
    expect((await letture()).opens).toBe(1);
    await api('POST', '/api/tracked/forget', { accountId: ida, messageId: (await trova(ida, 'Sent', 'Esca')).messageId });
  });

  it('rileggere la propria copia, anche con le immagini, non è un’apertura né un contenuto bloccato', async () => {
    await invia('Riletto', { track: true });
    for (const [c, f] of [[ida, 'Sent'], [teo, 'INBOX']] as const) {
      const d = await apri(await trova(c, f, 'Riletto'));
      expect(d.html).toContain('Riletto');
      expect(d.html).not.toContain('/i/');
      expect(d.remoteContentBlocked).toBe(0);
    }
    expect((await trova(ida, 'Sent', 'Riletto')).reads!.opens).toBe(0);
    // The received copy doesn't tell the recipient what the writer knows.
    expect((await trova(teo, 'INBOX', 'Riletto')).reads).toBeUndefined();
  });

  it('la riga che lo annuncia c’è solo se la si chiede, e mai senza l’immagine', async () => {
    await invia('Annunciato', { track: true, trackNotice: true });
    await invia('Zitto', { trackNotice: true });
    const testo = async (o: string) => (await apri(await trova(teo, 'INBOX', o))).html!;
    expect(await testo('Annunciato')).toMatch(/class="posta-avviso"[^>]*>Questo messaggio contiene un'immagine/);
    expect(await immagine('Annunciato')).toBeTruthy();
    for (const o of ['Zitto', 'Seguito']) expect(await testo(o)).not.toContain('posta-avviso');
  });

  it('gli inviati di tutte le caselle stanno in un elenco solo, e si possono filtrare', async () => {
    const r = await api<{ messages: MessageSummary[]; errors: unknown[] }>('GET', '/api/messages?folder=%5CSent');
    expect(r.errors).toEqual([]);
    expect(r.messages.length).toBeGreaterThan(3);
    expect(r.messages.every((m) => m.folder === 'Sent')).toBe(true);
    expect(r.messages.find((m) => m.subject === 'Seguito')!.reads).toBeTruthy();
    expect((await api<{ messages: MessageSummary[] }>('GET', '/api/messages')).messages.every((m) => m.folder === 'INBOX')).toBe(true);
  });

  it('un indirizzo inventato risponde uguale e non segna niente', async () => {
    const prima = ctx.righe('SELECT token, opens, auto_opens FROM tracked ORDER BY token');
    const vero = await chiedi((await immagine('Riletto'))!, BROWSER, 'HEAD');
    for (const u of [`/i/${'A'.repeat(22)}.gif`, '/i/x.gif', "/i/'%20OR%201=1.gif", '/i/niente']) {
      const r = await chiedi(u);
      expect([r.statusCode, r.headers['content-type'], r.rawPayload.length]).toEqual([200, vero.headers['content-type'], 43]);
    }
    expect(ctx.righe('SELECT token, opens, auto_opens FROM tracked ORDER BY token')).toEqual(prima);
  });

  it('annullato e tornato in Bozze ricorda la scelta', async () => {
    const { queued } = await invia('Ripensato', { track: true, undoSeconds: 30 });
    const { draft } = await api<{ draft: { accountId: string; folder: string; uid: number; uidValidity: string } }>('POST', `/api/outbox/${queued!.id}/cancel`, {});
    expect((await apri({ ...draft, accountId: ida, folder: 'Drafts' })).reads).toMatchObject({ opens: 0 });
  });

  it('elenca le mail seguite, a chi e se sono state aperte, ma non quelle mai partite', async () => {
    const elenco = async (c = cookie) => (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked', undefined, c)).messages;
    const l = await elenco();
    expect(l.map((m) => m.subject)).toEqual(['Annunciato', 'Riletto', 'Seguito']);
    expect(l[2]).toMatchObject({ accountId: ida, to: [{ address: TEO }], reads: { opens: 1, auto: true } });
    expect(Math.abs(Date.now() - Date.parse(l[2]!.sentAt))).toBeLessThan(120_000);
    // Subject and recipients aren't readable in the database.
    expect(ctx.righe('SELECT detail FROM tracked').map((r) => Buffer.from(Object.values(r as object)[0] as Uint8Array).toString('latin1')).join()).not.toMatch(/Seguito|teo@/);
    expect(await elenco(await ctx.entra('estranea'))).toEqual([]);
  });

  it('le mail seguite prima di questo elenco si ritrovano negli inviati', async () => {
    ctx.scrivi('UPDATE tracked SET detail = NULL');
    const l = (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked')).messages;
    expect(l.map((m) => m.subject)).toEqual(['Annunciato', 'Riletto', 'Seguito']);
    expect(l[2]!.to).toMatchObject([{ address: TEO }]);
  });

  it('dall’elenco si apre proprio quella mail, anche se l’oggetto non si può cercare', async () => {
    await invia('7', { track: true });
    const m = (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked')).messages.find((x) => x.subject === '7')!;
    const dove = `/api/tracked/open?${new URLSearchParams({ accountId: ida, messageId: m.messageId })}`;
    const giusta = await trova(ida, 'Sent', '7');
    expect(await api('GET', dove)).toEqual({ url: `/mail/${ida}/Sent?open=${ida}.${giusta.uidValidity}.${giusta.uid}` });
    // Not somebody else's, nor one that isn't followed.
    await expect(api('GET', dove, undefined, await ctx.entra('estranea'))).rejects.toThrow();
    await expect(api('GET', dove.replace(/messageId=.*/, 'messageId=%3Cboh%40x%3E'))).rejects.toThrow();
    await api('POST', '/api/tracked/forget', { accountId: ida, messageId: m.messageId });
  });

  it('una mail che non interessa più si toglie dall’elenco e non si segue più', async () => {
    const elenco = async () => (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked')).messages;
    const prima = await elenco();
    const via = prima[0]!;
    const token = String(ctx.righe('SELECT token, message_id FROM tracked').find((r) => r.message_id === via.messageId)!.token);
    await api('POST', '/api/tracked/forget', { accountId: via.accountId, messageId: via.messageId });
    expect((await elenco()).map((m) => m.messageId)).toEqual(prima.slice(1).map((m) => m.messageId));
    expect(ctx.righe('SELECT token FROM tracked').map((r) => r.token)).not.toContain(token);
    await expect(api('POST', '/api/tracked/forget', { accountId: via.accountId, messageId: via.messageId })).rejects.toThrow();
  });

  it('lo spam di tutte le caselle sta in un elenco solo', async () => {
    for (const [u, o] of [[IDA, 'Truffa a Ida'], [TEO, 'Truffa a Teo']] as const) {
      const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: u, pass: 'x' }, logger: false });
      await c.connect();
      await c.mailboxCreate('Junk').catch(() => undefined);
      await c.append('Junk', Buffer.from(`From: x@example.org\r\nTo: ${u}\r\nSubject: ${o}\r\nMessage-ID: <${o.replaceAll(' ', '-')}@x>\r\nDate: ${new Date().toUTCString()}\r\n\r\nciao`));
      await c.logout();
    }
    // The server remembers the folders of a mailbox for a while: a fresh start sees the new ones.
    await ctx.ferma();
    await ctx.avvia();
    const r = await api<{ messages: MessageSummary[]; errors: unknown[] }>('GET', '/api/messages?folder=%5CJunk');
    expect(r.errors).toEqual([]);
    expect(r.messages.map((m) => [m.folder, m.subject]).sort()).toEqual([['Junk', 'Truffa a Ida'], ['Junk', 'Truffa a Teo']]);
  });

  it('le bozze di tutte le caselle stanno in un elenco solo', async () => {
    for (const [u, o] of [[IDA, 'Bozza di Ida'], [TEO, 'Bozza di Teo']] as const) {
      const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: u, pass: 'x' }, logger: false });
      await c.connect();
      await c.mailboxCreate('Drafts').catch(() => undefined);
      await c.append('Drafts', Buffer.from(`From: ${u}\r\nTo: x@example.org\r\nSubject: ${o}\r\nMessage-ID: <${o.replaceAll(' ', '-')}@x>\r\nDate: ${new Date().toUTCString()}\r\n\r\nciao`), ['\\Draft']);
      await c.logout();
    }
    await ctx.ferma();
    await ctx.avvia();
    const r = await api<{ messages: MessageSummary[]; errors: unknown[] }>('GET', '/api/messages?folder=%5CDrafts');
    expect(r.errors).toEqual([]);
    // "Ripensato" is the send taken back in a test above: it went back to the drafts.
    expect(r.messages.map((m) => [m.folder, m.subject]).sort()).toEqual([['Drafts', 'Bozza di Ida'], ['Drafts', 'Bozza di Teo'], ['Drafts', 'Ripensato']]);
  });

  type Elenco = { messages: MessageSummary[]; errors: unknown[]; stale?: boolean };
  const unico = (folder: string, extra = '') => api<Elenco>('GET', `/api/messages?folder=%5C${folder}${extra}`);
  const azione = (m: MessageSummary, action: object) => api('POST', '/api/messages/actions', { messages: [{ accountId: m.accountId, folder: m.folder, uid: m.uid, uidValidity: m.uidValidity }], action });

  it('le contrassegnate di ogni cartella stanno insieme, appena segnate e finché lo sono', async () => {
    expect((await unico('Flagged')).messages).toEqual([]);
    const inviata = await trova(ida, 'Sent', 'Seguito');
    const arrivata = await trova(teo, 'INBOX', 'Riletto');
    const spam = await trova(teo, 'Junk', 'Truffa a Teo');
    for (const m of [inviata, arrivata, spam]) await azione(m, { type: 'flagged', value: true });
    // At once, from memory, and then for real. Spam stays out.
    for (const extra of ['&quick=1', '']) {
      const r = await unico('Flagged', extra);
      expect(!!r.stale).toBe(extra !== '');
      expect(r.errors).toEqual([]);
      expect(r.messages.map((m) => [m.accountId, m.folder, m.subject, m.flagged]).sort(), extra).toEqual([[ida, 'Sent', 'Seguito', true], [teo, 'INBOX', 'Riletto', true]].sort());
    }
    expect((await unico('Flagged', '&q=Seguito')).messages.map((m) => m.subject)).toEqual(['Seguito']);
    // "Mark all as read" here touches only these.
    const altra = await trova(teo, 'INBOX', 'Seguito');
    for (const m of [arrivata, altra]) await azione(m, { type: 'seen', value: false });
    await api('POST', '/api/folders/read', { accountId: null, folder: '\\Flagged' });
    expect([(await trova(teo, 'INBOX', 'Riletto')).seen, (await trova(teo, 'INBOX', 'Seguito')).seen]).toEqual([true, false]);
    await azione(arrivata, { type: 'flagged', value: false });
    for (const extra of ['&quick=1', '']) expect((await unico('Flagged', extra)).messages.map((m) => m.subject), extra).toEqual(['Seguito']);
  });

  it('il cestino di tutte le caselle sta in un elenco solo', async () => {
    await azione(await trova(ida, 'Junk', 'Truffa a Ida'), { type: 'delete' });
    const r = await unico('Trash');
    expect(r.errors).toEqual([]);
    expect(r.messages.map((m) => [m.accountId, m.folder, m.subject])).toEqual([[ida, 'Trash', 'Truffa a Ida']]);
  });

  it('dopo un riavvio le ultime mail di tutte le caselle ci sono subito, e su disco non si leggono', async () => {
    const vero = await api<Elenco>('GET', '/api/messages');
    expect(vero.messages.length).toBeGreaterThan(2);
    const salvato = Buffer.from(Object.values(ctx.righe('SELECT data FROM last_list')[0]!)[0] as Uint8Array).toString('latin1');
    expect(salvato).not.toMatch(/Seguito|teo@/);
    await ctx.ferma();
    await ctx.avvia();
    const subito = await api<Elenco>('GET', '/api/messages?quick=1');
    expect(subito.stale).toBe(true);
    const chi = (l: MessageSummary[]) => l.map((m) => [m.accountId, m.uid, m.subject, m.seen, m.snippet]);
    expect(chi(subito.messages)).toEqual(chi(vero.messages).slice(0, 30));
    // Without that mailbox, not even its messages.
    await api('DELETE', `/api/accounts/${teo}`);
    expect(ctx.righe('SELECT data FROM last_list')).toEqual([]);
  });
});
