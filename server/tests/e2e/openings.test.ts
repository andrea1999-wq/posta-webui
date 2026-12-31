import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { MessageDetail, MessageSummary, Reads, TrackedMessage } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Knowing whether a sent message was opened: only if asked, and without counting the writer. */
const gm = inject('greenmail');
const [IDA, TEO] = ['ida@example.com', 'teo@example.com'];
const BROWSER = 'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0';
let ctx: Engine;
let cookie = '';
let ida = '';
let teo = '';

async function api<T>(method: string, url: string, body?: unknown, c = cookie): Promise<T> {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie: c, 'x-posta': '1', 'content-type': 'application/json' },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  expect(r.statusCode, r.body).toBe(200);
  return JSON.parse(r.body) as T;
}
const mailbox = async (email: string) => {
  const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: email, password: `password-di-${email}` });
  return (
    await api<{ id: string }>('POST', '/api/accounts', {
      name: email,
      displayName: '',
      email,
      color: '#112233',
      imap: s(gm.imapPort),
      smtp: s(gm.smtpPort),
      appendSent: true,
    })
  ).id;
};
async function send(subject: string, extra: object = {}) {
  const f = new FormData();
  f.append(
    'payload',
    JSON.stringify({
      accountId: ida,
      to: TEO,
      cc: '',
      bcc: '',
      subject,
      html: `<p>${subject}</p>`,
      inReplyTo: null,
      references: [],
      forwardFrom: null,
      replaceDraft: null,
      answering: null,
      ...extra,
    }),
  );
  const q = new Request('http://x/', { method: 'POST', body: f });
  const r = await ctx.inject({
    method: 'POST',
    url: '/api/send',
    headers: { cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
    payload: Buffer.from(await q.arrayBuffer()),
  });
  expect(r.statusCode, r.body).toBe(200);
  return JSON.parse(r.body) as { messageId: string; queued?: { id: string } };
}
const find = async (accountId: string, folder: string, subject: string) =>
  (
    await api<{ messages: MessageSummary[] }>('GET', `/api/messages?accountId=${accountId}&folder=${folder}`)
  ).messages.find((m) => m.subject === subject)!;
const open = (m: { accountId: string; folder: string; uid: number; uidValidity: string }, c = cookie) =>
  api<MessageDetail>(
    'GET',
    `/api/message?accountId=${m.accountId}&folder=${m.folder}&uid=${m.uid}&uidValidity=${m.uidValidity}&remote=1`,
    undefined,
    c,
  );
/** The image address, as the recipient gets it. */
async function image(subject: string) {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: TEO, pass: 'x' },
    logger: false,
  });
  await c.connect();
  await c.mailboxOpen('INBOX');
  const m = (await c.fetchAll('1:*', { source: true, envelope: true })).find((x) => x.envelope!.subject === subject)!;
  await c.logout();
  const raw = m.source!.toString();
  const plan =
    raw.replace(/=\r\n/g, '').replace(/=3D/g, '=') +
    [...raw.matchAll(/base64\r\n(?:[^\r\n]+\r\n)*\r\n([A-Za-z0-9+/=\r\n]+)/g)]
      .map((x) => Buffer.from(x[1]!, 'base64').toString())
      .join('');
  return /src="http:\/\/localhost:\d+(\/i\/[\w-]{22}\.gif)"/.exec(plan)?.[1];
}
/** As if it had left an hour ago: right after, whoever asks is a filter. */
const letAnHourPass = () => ctx.write('UPDATE tracked SET left_at = left_at - 3600000');
const ask = (url: string, ua?: string, method = 'GET') =>
  ctx.inject({ method, url, headers: { 'user-agent': ua ?? BROWSER, 'sec-fetch-site': 'cross-site' } });

beforeAll(async () => {
  ctx = new Engine();
  await ctx.startUp();
  cookie = await ctx.enter();
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: IDA, pass: 'x' },
    logger: false,
  });
  await c.connect();
  for (const f of ['Sent', 'Drafts', 'Trash']) await c.mailboxCreate(f).catch(() => undefined);
  await c.logout();
  ida = await mailbox(IDA);
  teo = await mailbox(TEO);
});
afterAll(() => ctx.close());

describe('aperture dei messaggi spediti', () => {
  it('senza chiederlo non c’è nessuna immagine', async () => {
    await send('Semplice');
    expect(await image('Semplice')).toBeUndefined();
    const m = await find(ida, 'Sent', 'Semplice');
    expect(m.reads).toBeUndefined();
    expect((await open(m)).reads).toBeUndefined();
    expect((await api<{ preferences: { trackOpens: boolean } }>('GET', '/api/me')).preferences.trackOpens).toBe(false);
  });

  it('conta le aperture del destinatario, avvisa la pagina aperta e non conserva chi è stato', async () => {
    await send('Seguito', { track: true });
    const url = (await image('Seguito'))!;
    expect(url).toBeTruthy();
    const nothing: Reads = { opens: 0, first: null, last: null, auto: false };
    const m = await find(ida, 'Sent', 'Seguito');
    expect(m.reads).toEqual(nothing);

    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    const notice = new Promise<Record<string, unknown>>((ok) =>
      ws.on('message', (d) => {
        const e = JSON.parse(String(d));
        if (e.type === 'reads') ok(e);
      }),
    );
    // Whoever downloads images automatically isn't a reader, nor is whoever only checks whether the address exists.
    await ask(url, BROWSER, 'HEAD');
    expect((await open(m)).reads).toEqual(nothing);
    await ask(url, 'Mozilla/5.0');
    expect((await open(m)).reads).toEqual({ ...nothing, auto: true });
    expect(await notice).toMatchObject({ accountId: ida, messageId: m.messageId, reads: { opens: 0, auto: true } });
    ws.close();

    // Just delivered: the checks of whoever receives it, even if they call themselves a browser.
    await ask(url);
    expect((await open(m)).reads).toEqual({ ...nothing, auto: true });
    letAnHourPass();
    const r = await ask(url);
    expect(r.statusCode).toBe(200);
    expect(r.headers).toMatchObject({
      'content-type': 'image/gif',
      'cache-control': 'private, no-store, max-age=0',
      'cross-origin-resource-policy': 'cross-origin',
    });
    await ask(url);
    const seen = (await find(ida, 'Sent', 'Seguito')).reads!;
    expect(seen).toMatchObject({ opens: 1, auto: true });
    expect(Math.abs(Date.now() - Date.parse(seen.first!))).toBeLessThan(60_000);
    expect(JSON.stringify(ctx.rows('SELECT * FROM tracked'))).not.toMatch(/127\.0\.0\.1|Firefox/);
  });

  it('chi segue l’esca è un programma: la sua apertura non conta', async () => {
    await send('Esca', { track: true });
    letAnHourPass();
    const url = (await image('Esca'))!;
    const reads = async () => (await find(ida, 'Sent', 'Esca')).reads!;
    await ask(url);
    expect(await reads()).toMatchObject({ opens: 1, auto: false });
    const r = await ask(url.replace('.gif', '.htm'));
    expect([r.statusCode, r.rawPayload.length]).toEqual([204, 0]);
    expect(await reads()).toEqual({ opens: 0, first: null, last: null, auto: true });
    await ask(url);
    expect((await reads()).opens).toBe(0);
    await ctx.write('UPDATE tracked SET trap_at = 1');
    await ask(url);
    expect((await reads()).opens).toBe(1);
    await api('POST', '/api/tracked/forget', {
      accountId: ida,
      messageId: (await find(ida, 'Sent', 'Esca')).messageId,
    });
  });

  it('rileggere la propria copia, anche con le immagini, non è un’apertura né un contenuto bloccato', async () => {
    await send('Riletto', { track: true });
    for (const [c, f] of [
      [ida, 'Sent'],
      [teo, 'INBOX'],
    ] as const) {
      const d = await open(await find(c, f, 'Riletto'));
      expect(d.html).toContain('Riletto');
      expect(d.html).not.toContain('/i/');
      expect(d.remoteContentBlocked).toBe(0);
    }
    expect((await find(ida, 'Sent', 'Riletto')).reads!.opens).toBe(0);
    // The received copy doesn't tell the recipient what the writer knows.
    expect((await find(teo, 'INBOX', 'Riletto')).reads).toBeUndefined();
  });

  it('la riga che lo annuncia c’è solo se la si chiede, e mai senza l’immagine', async () => {
    await send('Annunciato', { track: true, trackNotice: true });
    await send('Zitto', { trackNotice: true });
    const text = async (o: string) => (await open(await find(teo, 'INBOX', o))).html!;
    expect(await text('Annunciato')).toMatch(/class="posta-avviso"[^>]*>Questo messaggio contiene un'immagine/);
    expect(await image('Annunciato')).toBeTruthy();
    for (const o of ['Zitto', 'Seguito']) expect(await text(o)).not.toContain('posta-avviso');
  });

  it('gli inviati di tutte le caselle stanno in un elenco solo, e si possono filtrare', async () => {
    const r = await api<{ messages: MessageSummary[]; errors: unknown[] }>('GET', '/api/messages?folder=%5CSent');
    expect(r.errors).toEqual([]);
    expect(r.messages.length).toBeGreaterThan(3);
    expect(r.messages.every((m) => m.folder === 'Sent')).toBe(true);
    expect(r.messages.find((m) => m.subject === 'Seguito')!.reads).toBeTruthy();
    expect(
      (await api<{ messages: MessageSummary[] }>('GET', '/api/messages')).messages.every((m) => m.folder === 'INBOX'),
    ).toBe(true);
  });

  it('un indirizzo inventato risponde uguale e non segna niente', async () => {
    const before = ctx.rows('SELECT token, opens, auto_opens FROM tracked ORDER BY token');
    const real = await ask((await image('Riletto'))!, BROWSER, 'HEAD');
    for (const u of [`/i/${'A'.repeat(22)}.gif`, '/i/x.gif', "/i/'%20OR%201=1.gif", '/i/niente']) {
      const r = await ask(u);
      expect([r.statusCode, r.headers['content-type'], r.rawPayload.length]).toEqual([
        200,
        real.headers['content-type'],
        43,
      ]);
    }
    expect(ctx.rows('SELECT token, opens, auto_opens FROM tracked ORDER BY token')).toEqual(before);
  });

  it('annullato e tornato in Bozze ricorda la scelta', async () => {
    const { queued } = await send('Ripensato', { track: true, undoSeconds: 30 });
    const { draft } = await api<{ draft: { accountId: string; folder: string; uid: number; uidValidity: string } }>(
      'POST',
      `/api/outbox/${queued!.id}/cancel`,
      {},
    );
    expect((await open({ ...draft, accountId: ida, folder: 'Drafts' })).reads).toMatchObject({ opens: 0 });
  });

  it('elenca le mail seguite, a chi e se sono state aperte, ma non quelle mai partite', async () => {
    const listing = async (c = cookie) =>
      (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked', undefined, c)).messages;
    const l = await listing();
    expect(l.map((m) => m.subject)).toEqual(['Annunciato', 'Riletto', 'Seguito']);
    expect(l[2]).toMatchObject({ accountId: ida, to: [{ address: TEO }], reads: { opens: 1, auto: true } });
    expect(Math.abs(Date.now() - Date.parse(l[2]!.sentAt))).toBeLessThan(120_000);
    // Subject and recipients aren't readable in the database.
    expect(
      ctx
        .rows('SELECT detail FROM tracked')
        .map((r) => Buffer.from(Object.values(r as object)[0] as Uint8Array).toString('latin1'))
        .join(),
    ).not.toMatch(/Seguito|teo@/);
    expect(await listing(await ctx.enter('estranea'))).toEqual([]);
  });

  it('le mail seguite prima di questo elenco si ritrovano negli inviati', async () => {
    ctx.write('UPDATE tracked SET detail = NULL');
    const l = (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked')).messages;
    expect(l.map((m) => m.subject)).toEqual(['Annunciato', 'Riletto', 'Seguito']);
    expect(l[2]!.to).toMatchObject([{ address: TEO }]);
  });

  it('dall’elenco si apre proprio quella mail, anche se l’oggetto non si può cercare', async () => {
    await send('7', { track: true });
    const m = (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked')).messages.find(
      (x) => x.subject === '7',
    )!;
    const where = `/api/tracked/open?${new URLSearchParams({ accountId: ida, messageId: m.messageId })}`;
    const right = await find(ida, 'Sent', '7');
    expect(await api('GET', where)).toEqual({ url: `/mail/${ida}/Sent?open=${ida}.${right.uidValidity}.${right.uid}` });
    // Not somebody else's, nor one that isn't followed.
    await expect(api('GET', where, undefined, await ctx.enter('estranea'))).rejects.toThrow();
    await expect(api('GET', where.replace(/messageId=.*/, 'messageId=%3Cboh%40x%3E'))).rejects.toThrow();
    await api('POST', '/api/tracked/forget', { accountId: ida, messageId: m.messageId });
  });

  it('una mail che non interessa più si toglie dall’elenco e non si segue più', async () => {
    const listing = async () => (await api<{ messages: TrackedMessage[] }>('GET', '/api/tracked')).messages;
    const before = await listing();
    const closed = before[0]!;
    const token = String(
      ctx.rows('SELECT token, message_id FROM tracked').find((r) => r.message_id === closed.messageId)!.token,
    );
    await api('POST', '/api/tracked/forget', { accountId: closed.accountId, messageId: closed.messageId });
    expect((await listing()).map((m) => m.messageId)).toEqual(before.slice(1).map((m) => m.messageId));
    expect(ctx.rows('SELECT token FROM tracked').map((r) => r.token)).not.toContain(token);
    await expect(
      api('POST', '/api/tracked/forget', { accountId: closed.accountId, messageId: closed.messageId }),
    ).rejects.toThrow();
  });

  it('lo spam di tutte le caselle sta in un elenco solo', async () => {
    for (const [u, o] of [
      [IDA, 'Truffa a Ida'],
      [TEO, 'Truffa a Teo'],
    ] as const) {
      const c = new ImapFlow({
        host: gm.host,
        port: gm.imapPort,
        secure: false,
        doSTARTTLS: false,
        auth: { user: u, pass: 'x' },
        logger: false,
      });
      await c.connect();
      await c.mailboxCreate('Junk').catch(() => undefined);
      await c.append(
        'Junk',
        Buffer.from(
          `From: x@example.org\r\nTo: ${u}\r\nSubject: ${o}\r\nMessage-ID: <${o.replaceAll(' ', '-')}@x>\r\nDate: ${new Date().toUTCString()}\r\n\r\nciao`,
        ),
      );
      await c.logout();
    }
    // The server remembers the folders of a mailbox for a while: a fresh start sees the new ones.
    await ctx.stop();
    await ctx.startUp();
    const r = await api<{ messages: MessageSummary[]; errors: unknown[] }>('GET', '/api/messages?folder=%5CJunk');
    expect(r.errors).toEqual([]);
    expect(r.messages.map((m) => [m.folder, m.subject]).sort()).toEqual([
      ['Junk', 'Truffa a Ida'],
      ['Junk', 'Truffa a Teo'],
    ]);
  });

  it('le bozze di tutte le caselle stanno in un elenco solo', async () => {
    for (const [u, o] of [
      [IDA, 'Bozza di Ida'],
      [TEO, 'Bozza di Teo'],
    ] as const) {
      const c = new ImapFlow({
        host: gm.host,
        port: gm.imapPort,
        secure: false,
        doSTARTTLS: false,
        auth: { user: u, pass: 'x' },
        logger: false,
      });
      await c.connect();
      await c.mailboxCreate('Drafts').catch(() => undefined);
      await c.append(
        'Drafts',
        Buffer.from(
          `From: ${u}\r\nTo: x@example.org\r\nSubject: ${o}\r\nMessage-ID: <${o.replaceAll(' ', '-')}@x>\r\nDate: ${new Date().toUTCString()}\r\n\r\nciao`,
        ),
        ['\\Draft'],
      );
      await c.logout();
    }
    await ctx.stop();
    await ctx.startUp();
    const r = await api<{ messages: MessageSummary[]; errors: unknown[] }>('GET', '/api/messages?folder=%5CDrafts');
    expect(r.errors).toEqual([]);
    // "Ripensato" is the send taken back in a test above: it went back to the drafts.
    expect(r.messages.map((m) => [m.folder, m.subject]).sort()).toEqual([
      ['Drafts', 'Bozza di Ida'],
      ['Drafts', 'Bozza di Teo'],
      ['Drafts', 'Ripensato'],
    ]);
  });

  type MessageList = { messages: MessageSummary[]; errors: unknown[]; stale?: boolean };
  const unique = (folder: string, extra = '') => api<MessageList>('GET', `/api/messages?folder=%5C${folder}${extra}`);
  const action = (m: MessageSummary, action: object) =>
    api('POST', '/api/messages/actions', {
      messages: [{ accountId: m.accountId, folder: m.folder, uid: m.uid, uidValidity: m.uidValidity }],
      action,
    });

  it('le contrassegnate di ogni cartella stanno insieme, appena segnate e finché lo sono', async () => {
    expect((await unique('Flagged')).messages).toEqual([]);
    const sent = await find(ida, 'Sent', 'Seguito');
    const arrived = await find(teo, 'INBOX', 'Riletto');
    const spam = await find(teo, 'Junk', 'Truffa a Teo');
    for (const m of [sent, arrived, spam]) await action(m, { type: 'flagged', value: true });
    // At once, from memory, and then for real. Spam stays out.
    for (const extra of ['&quick=1', '']) {
      const r = await unique('Flagged', extra);
      expect(!!r.stale).toBe(extra !== '');
      expect(r.errors).toEqual([]);
      expect(r.messages.map((m) => [m.accountId, m.folder, m.subject, m.flagged]).sort(), extra).toEqual(
        [
          [ida, 'Sent', 'Seguito', true],
          [teo, 'INBOX', 'Riletto', true],
        ].sort(),
      );
    }
    expect((await unique('Flagged', '&q=Seguito')).messages.map((m) => m.subject)).toEqual(['Seguito']);
    // "Mark all as read" here touches only these.
    const second = await find(teo, 'INBOX', 'Seguito');
    for (const m of [arrived, second]) await action(m, { type: 'seen', value: false });
    await api('POST', '/api/folders/read', { accountId: null, folder: '\\Flagged' });
    expect([(await find(teo, 'INBOX', 'Riletto')).seen, (await find(teo, 'INBOX', 'Seguito')).seen]).toEqual([
      true,
      false,
    ]);
    await action(arrived, { type: 'flagged', value: false });
    for (const extra of ['&quick=1', ''])
      expect(
        (await unique('Flagged', extra)).messages.map((m) => m.subject),
        extra,
      ).toEqual(['Seguito']);
  });

  it('il cestino di tutte le caselle sta in un elenco solo', async () => {
    await action(await find(ida, 'Junk', 'Truffa a Ida'), { type: 'delete' });
    const r = await unique('Trash');
    expect(r.errors).toEqual([]);
    expect(r.messages.map((m) => [m.accountId, m.folder, m.subject])).toEqual([[ida, 'Trash', 'Truffa a Ida']]);
  });

  it('dopo un riavvio le ultime mail di tutte le caselle ci sono subito, e su disco non si leggono', async () => {
    const real = await api<MessageList>('GET', '/api/messages');
    expect(real.messages.length).toBeGreaterThan(2);
    const saved = Buffer.from(Object.values(ctx.rows('SELECT data FROM last_list')[0]!)[0] as Uint8Array).toString(
      'latin1',
    );
    expect(saved).not.toMatch(/Seguito|teo@/);
    await ctx.stop();
    await ctx.startUp();
    const atOnce = await api<MessageList>('GET', '/api/messages?quick=1');
    expect(atOnce.stale).toBe(true);
    const who = (l: MessageSummary[]) => l.map((m) => [m.accountId, m.uid, m.subject, m.seen, m.snippet]);
    expect(who(atOnce.messages)).toEqual(who(real.messages).slice(0, 30));
    // Without that mailbox, not even its messages.
    await api('DELETE', `/api/accounts/${teo}`);
    expect(ctx.rows('SELECT data FROM last_list')).toEqual([]);
  });
});
