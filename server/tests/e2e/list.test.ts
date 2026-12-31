import crypto from 'node:crypto';
import net, { type AddressInfo } from 'node:net';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { ListResponse, ServerEvent } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/**
 * The list must never wait for the search of the rest of the conversations: on some servers it takes tens of seconds.
 * In front of GreenMail there's a relay that slows it down or refuses it, and can pose as Gmail.
 */
const gm = inject('greenmail');
const mode = { wait: 0, refuse: false, deaf: false, gmail: false, delayed: 0, outlook: false, mark: 0 };
let commands: string[] = [];
let connected = 0;
let ctx: Engine;
let cookie = '';
let port = 0;
let passing: net.Server;

const numbers = (s: string) =>
  s.split(',').flatMap((x) => {
    const [a, b] = x.split(':').map(Number);
    return Array.from({ length: (b ?? a!) - a! + 1 }, (_, i) => a! + i);
  });
const H = { 'x-posta': '1', 'content-type': 'application/json' };
const server = (user: string, port: number) => ({ host: gm.host, port, tls: 'none' as const, user, password: 'pw' });

async function mailbox(name: string) {
  const email = `${name}@example.com`;
  const r = await ctx.inject({
    method: 'POST',
    url: '/api/accounts',
    headers: { ...H, cookie },
    payload: JSON.stringify({
      name: name,
      displayName: name,
      email,
      color: '#123456',
      imap: server(email, port),
      smtp: server(email, gm.smtpPort),
      appendSent: false,
    }),
  });
  expect(r.statusCode, r.body).toBe(200);
  return (JSON.parse(r.body) as { id: string }).id;
}
async function withImap(name: string, fn: (c: ImapFlow) => Promise<unknown>) {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: `${name}@example.com`, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  await c.connect();
  try {
    await fn(c);
  } finally {
    await c.logout();
  }
}
const raw = (id: string, subject: string, parent?: string) =>
  Buffer.from(
    `From: uno@example.com\r\nTo: due@example.com\r\nSubject: ${subject}\r\nDate: ${new Date().toUTCString()}\r\nMessage-ID: <${id}@example.com>\r\n${parent ? `In-Reply-To: <${parent}@example.com>\r\nReferences: <${parent}@example.com>\r\n` : ''}Content-Type: text/plain\r\n\r\nciao\r\n`,
  );
/** A question in the inbox, my reply only in Sent and an unrelated message. */
async function fill(name: string) {
  const id = `${name}-${crypto.randomUUID().slice(0, 8)}`;
  await withImap(name, async (c) => {
    await c.mailboxCreate('Sent').catch(() => undefined);
    await c.append('INBOX', raw(id, 'Domanda'), []);
    await c.append('INBOX', raw(`${id}-altro`, 'Altro'), []);
    await c.append('Sent', raw(`${id}-r`, 'Re: Domanda', id), ['\\Seen']);
    await c.append('Sent', raw(`${id}-x`, "Non c'entra"), ['\\Seen']);
  });
  return id;
}
async function listing(a: string, extra = '') {
  const t = Date.now();
  const r = await ctx.inject({
    method: 'GET',
    url: `/api/messages?accountId=${a}&folder=INBOX${extra}`,
    headers: { ...H, cookie },
  });
  expect(r.statusCode, r.body).toBe(200);
  return { ...(JSON.parse(r.body) as ListResponse), ms: Date.now() - t };
}
const open = (a: string, m: { uid: number; uidValidity: string }) =>
  ctx.inject({
    method: 'GET',
    url: `/api/message?${new URLSearchParams({ accountId: a, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`,
    headers: { ...H, cookie },
  });
const objects = (l: { subject: string }[]) => l.map((m) => m.subject).sort();
async function events() {
  const l: ServerEvent[] = [];
  const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
  ws.on('message', (d) => l.push(JSON.parse(String(d)) as ServerEvent));
  return { l, close: () => ws.close(), threads: () => l.filter((e) => e.type === 'threads').length };
}
const waitUntil = async (f: () => boolean, ms = 8000) => {
  for (const t = Date.now(); !f();) {
    if (Date.now() - t > ms) throw new Error('attesa finita');
    await new Promise((r) => setTimeout(r, 30));
  }
};
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

beforeAll(async () => {
  passing = net.createServer((c) => {
    connected++;
    const d = net.connect(gm.imapPort, gm.host);
    let howMany = 0;
    let delayed = false;
    d.on('data', (b) => {
      const s = b.toString('latin1');
      const n = /\* (\d+) EXISTS/.exec(s);
      if (n) howMany = Number(n[1]);
      c.write(mode.gmail ? Buffer.from(s.replace(/^(\* CAPABILITY [^\r]*)/m, '$1 X-GM-EXT-1'), 'latin1') : b);
    });
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const r = b.toString('latin1');
      commands.push(r.trim());
      const tag = r.split(' ')[0];
      delayed ||= /LOGIN|AUTHENTICATE/.test(r) && r.includes('tarda@');
      if (delayed && mode.delayed) return void setTimeout(() => d.writable && d.write(b), mode.delayed);
      const f = /UID FETCH (\S+) \(UID X-GM-THRID\)/.exec(r);
      if (f)
        return void c.write(
          numbers(f[1]!)
            .map((u) => `* ${u} FETCH (UID ${u} X-GM-THRID 1893456789012345678)\r\n`)
            .join('') + `${tag} OK fatto\r\n`,
        );
      if (/UID SEARCH .*X-GM-THRID/.test(r))
        return void c.write(
          `* SEARCH ${Array.from({ length: howMany }, (_, i) => i + 1).join(' ')}\r\n${tag} OK fatto\r\n`,
        );
      if (mode.mark && /UID STORE /.test(r)) return void setTimeout(() => d.writable && d.write(b), mode.mark);
      if (mode.outlook && /^\S+ FETCH \*/.test(r))
        return void c.write(`${tag} BAD The specified message set is invalid.\r\n`);
      if (mode.deaf && /UID SEARCH .*(SUBJECT|TEXT) /.test(r)) return void c.write(`${tag} NO non so cercare\r\n`);
      if (/HEADER REFERENCES/.test(r)) {
        if (mode.refuse) return void c.write(`${tag} NO troppo complicato\r\n`);
        if (mode.wait) return void setTimeout(() => d.writable && d.write(b), mode.wait);
      }
      d.write(b);
    });
  });
  await new Promise<void>((ok) => passing.listen(0, '127.0.0.1', ok));
  port = (passing.address() as AddressInfo).port;
  ctx = new Engine();
  await ctx.startUp();
  cookie = await ctx.enter();
});
afterAll(async () => {
  await ctx?.close();
  passing?.close();
});

describe('elenco svelto', () => {
  it("con un server lento l'elenco arriva subito e le conversazioni dopo, una volta sola", async () => {
    mode.wait = 2500;
    await fill('lenta');
    const a = await mailbox('lenta');
    const e = await events();
    const first = await listing(a);
    expect(first.ms).toBeLessThan(2000);
    expect(objects(first.messages)).toEqual(['Altro', 'Domanda']);
    expect(first.related).toEqual([]);
    // Meanwhile reading works: the search doesn't take up the reader's connection.
    const m = first.messages[0]!;
    const t = Date.now();
    expect(
      (
        await ctx.inject({
          method: 'GET',
          url: `/api/message?${new URLSearchParams({ accountId: a, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`,
          headers: { ...H, cookie },
        })
      ).statusCode,
    ).toBe(200);
    expect(Date.now() - t).toBeLessThan(1000);
    await waitUntil(() => e.threads() > 0, 15_000);
    commands = [];
    const second = await listing(a);
    expect(objects(second.related)).toEqual(['Re: Domanda']);
    expect(second.ms).toBeLessThan(1500);
    // What was already searched isn't searched again, and without news the page isn't disturbed.
    await pause(1200);
    expect(commands.filter((c) => /HEADER/.test(c))).toEqual([]);
    expect(e.threads()).toBe(1);
    e.close();
    mode.wait = 0;
  });
  it("se il server rifiuta la ricerca l'elenco c'è lo stesso e non si insiste", async () => {
    mode.refuse = true;
    await fill('rifiuta');
    const a = await mailbox('rifiuta');
    expect(objects((await listing(a)).messages)).toEqual(['Altro', 'Domanda']);
    await pause(300);
    commands = [];
    expect((await listing(a)).messages).toHaveLength(2);
    await pause(300);
    expect(commands.filter((c) => /HEADER REFERENCES/.test(c))).toEqual([]);
    mode.refuse = false;
  });
  it('se il server rifiuta di cercare lo si dice: non è "nessun risultato"', async () => {
    await fill('sorda');
    const a = await mailbox('sorda');
    mode.deaf = true;
    const r = await listing(a, '&q=Domanda');
    mode.deaf = false;
    expect(r.messages).toEqual([]);
    expect(r.errors).toMatchObject([{ accountId: a }]);
    expect(objects((await listing(a, '&q=Domanda')).messages)).toEqual(['Domanda']);
    expect((await listing(a, '&q=inesistente')).errors).toEqual([]);
  });
  it('su Gmail usa il numero della conversazione e non cerca mai nelle intestazioni', async () => {
    mode.gmail = true;
    await fill('gmail');
    commands = [];
    const a = await mailbox('gmail');
    const r = await listing(a);
    expect(objects(r.related)).toEqual(['Re: Domanda']);
    expect(commands.some((c) => /X-GM-THRID 1893456789012345678/.test(c))).toBe(true);
    expect(commands.filter((c) => /HEADER (REFERENCES|IN-REPLY-TO|MESSAGE-ID)/.test(c))).toEqual([]);
    mode.gmail = false;
  });
  it('"segna tutto come letto" non blocca chi legge e finisce da solo anche se ci mette tanto', async () => {
    await fill('tanti');
    const a = await mailbox('tanti');
    const { messages } = await listing(a);
    const e = await events();
    await pause(3000);
    mode.mark = 10_000;
    const t = Date.now();
    const mark = ctx.inject({
      method: 'POST',
      url: '/api/folders/read',
      headers: { ...H, cookie },
      payload: JSON.stringify({ accountId: a, folder: 'INBOX' }),
    });
    await waitUntil(() => commands.some((c) => /UID STORE /.test(c)));
    // Meanwhile lists and messages don't wait for it.
    expect((await listing(a)).ms).toBeLessThan(2000);
    const t2 = Date.now();
    expect((await open(a, messages[0]!)).statusCode).toBe(200);
    expect(Date.now() - t2).toBeLessThan(1000);
    expect(JSON.parse((await mark).body)).toEqual({ marked: [], errors: [], pending: true });
    expect(Date.now() - t).toBeLessThan(9900);
    const finished = () => e.l.filter((x) => x.type === 'readAll');
    expect(finished()).toEqual([]);
    await waitUntil(() => finished().length > 0, 15_000);
    mode.mark = 0;
    expect(finished()).toEqual([{ type: 'readAll', marked: 2, errors: [] }]);
    expect((await listing(a)).messages.map((m) => m.seen)).toEqual([true, true]);
    e.close();
  }, 40_000);
  it('i messaggi che di solito si aprono sono già scaricati, con i segni giusti, e spariscono se eliminati', async () => {
    await fill('prevista');
    const a = await mailbox('prevista');
    await listing(a);
    commands = [];
    const e = await events();
    await waitUntil(() => commands.some((c) => /INTERNALDATE BODY\.PEEK\[\]\)/.test(c)), 15_000);
    await pause(1500);
    const { messages } = await listing(a);
    const m = messages.find((x) => x.subject === 'Altro')!;
    commands = [];
    const r = await open(a, m);
    expect(JSON.parse(r.body)).toMatchObject({
      subject: 'Altro',
      text: expect.stringContaining('ciao'),
      seen: false,
      flagged: false,
    });
    expect(commands.filter((c) => new RegExp(`UID FETCH ${m.uid} `).test(c))).toEqual([]);
    // Downloading ahead doesn't mark as read; our own actions show at once.
    const action = (action: unknown) =>
      ctx.inject({
        method: 'POST',
        url: '/api/messages/actions',
        headers: { ...H, cookie },
        payload: JSON.stringify({
          messages: [{ accountId: a, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity }],
          action,
        }),
      });
    await action({ type: 'seen', value: true });
    await action({ type: 'flagged', value: true });
    expect(JSON.parse((await open(a, m)).body)).toMatchObject({ seen: true, flagged: true });
    // What was opened is counted once, as fingerprints.
    expect(ctx.rows('SELECT opened FROM habit_messages')).toContainEqual({ opened: 1 });
    expect(
      ctx
        .rows('SELECT word FROM habit_words')
        .map((x) => Buffer.from(x.word as Uint8Array).toString('latin1'))
        .join(),
    ).not.toMatch(/altro|example/i);
    // Another user can't get at it.
    const ownCookie = cookie;
    cookie = await ctx.enter('curioso');
    expect((await open(a, m)).statusCode).toBe(404);
    cookie = ownCookie;
    await withImap('prevista', async (c) => {
      await c.mailboxOpen('INBOX');
      await c.messageDelete(String(m.uid), { uid: true });
    });
    await listing(a);
    await waitUntil(() => commands.length > 0);
    await pause(3000);
    expect((await open(a, m)).statusCode).toBe(404);
    e.close();
  }, 40_000);
  it('Outlook rifiuta "FETCH *": conversazioni e posta nuova funzionano lo stesso', async () => {
    const ownCookie = cookie;
    cookie = await ctx.enter('outlook');
    mode.outlook = true;
    const id = await fill('outlook');
    const a = await mailbox('outlook');
    expect(objects((await listing(a)).related)).toEqual(['Re: Domanda']);
    // The phone app: new mail is looked at only if there's someone to tell.
    const c = new AbortController();
    await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications`, {
      headers: { cookie, 'x-posta': '1' },
      signal: c.signal,
    });
    const e = await events();
    await pause(1500);
    const before = e.l.length;
    await withImap('outlook', (i) => i.append('INBOX', raw(`${id}-n`, 'Nuova'), []));
    await waitUntil(() => e.l.length > before);
    await pause(500);
    expect(
      ctx.journal
        .split('\n')
        .filter((r) => r.includes(a) && /sorveglianza interrotta|conversazioni non completate/.test(r)),
    ).toEqual([]);
    c.abort();
    e.close();
    mode.outlook = false;
    cookie = ownCookie;
  });
  it('la seconda apertura è immediata, segue le azioni e non esce dal suo utente', async () => {
    await fill('pronta');
    const a = await mailbox('pronta');
    // The first time there's nothing to remember: the answer is already the real one.
    const real = await listing(a, '&quick=1');
    expect(real.stale).toBeUndefined();
    const before = connected;
    commands = [];
    const q = await listing(a, '&quick=1');
    expect(q.stale).toBe(true);
    expect(q.ms).toBeLessThan(300);
    expect([objects(q.messages), objects(q.related)]).toEqual([['Altro', 'Domanda'], ['Re: Domanda']]);
    expect(commands).toEqual([]);
    expect(connected).toBe(before);
    // The first time a search asks the mail server; made again, what it found last time comes at once.
    expect((await listing(a, '&quick=1&q=Domanda')).stale).toBeUndefined();
    await new Promise((r) => setTimeout(r, 300));
    commands = [];
    const c = await listing(a, '&quick=1&q=Domanda');
    expect([c.stale, objects(c.messages), commands]).toEqual([true, ['Domanda'], []]);
    // Without `quick`, or with another page size, memory has no part.
    for (const x of ['&q=Domanda', '&quick=1&limit=1']) expect((await listing(a, x)).stale, x).toBeUndefined();
    const [d, x] = [q.messages.find((m) => m.subject === 'Domanda')!, q.messages.find((m) => m.subject === 'Altro')!];
    const action = (m: typeof d, action: unknown) =>
      ctx.inject({
        method: 'POST',
        url: '/api/messages/actions',
        headers: { ...H, cookie },
        payload: JSON.stringify({
          messages: [{ accountId: a, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity }],
          action,
        }),
      });
    expect((await action(d, { type: 'seen', value: true })).statusCode).toBe(200);
    expect((await action(x, { type: 'archive' })).statusCode).toBe(200);
    const after = await listing(a, '&quick=1');
    expect(after.stale).toBe(true);
    expect(after.messages.map((m) => [m.subject, m.seen])).toEqual([['Domanda', true]]);
    const other = await ctx.enter('estraneo');
    expect(
      (
        await ctx.inject({
          method: 'GET',
          url: `/api/messages?accountId=${a}&folder=INBOX&quick=1`,
          headers: { ...H, cookie: other },
        })
      ).statusCode,
    ).toBe(404);
    expect(
      (
        await ctx.inject({
          method: 'GET',
          url: `/api/messages?accountId=${a}&folder=INBOX&quick=1&q=Domanda`,
          headers: { ...H, cookie: other },
        })
      ).statusCode,
    ).toBe(404);
    // Once the mailbox is removed, nothing stays in memory either.
    expect(
      (await ctx.inject({ method: 'DELETE', url: `/api/accounts/${a}`, headers: { ...H, cookie } })).statusCode,
    ).toBe(200);
    expect(
      (
        await ctx.inject({
          method: 'GET',
          url: `/api/messages?accountId=${a}&folder=INBOX&quick=1`,
          headers: { ...H, cookie },
        })
      ).statusCode,
    ).toBe(404);
  });
  it("con l'app chiusa l'elenco si prepara da solo quando arriva posta", async () => {
    const id = await fill('chiusa');
    const only = await ctx.enter('solo');
    const ownCookie = cookie;
    cookie = only;
    const a = await mailbox('chiusa');
    const c = new AbortController();
    // The phone app: gets alerts but isn't an open page.
    const app = fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications`, {
      headers: { cookie: only, 'x-posta': '1' },
      signal: c.signal,
    });
    await app;
    await pause(3500);
    const r = await listing(a, '&quick=1');
    expect(r.stale).toBe(true);
    await withImap('chiusa', (i) => i.append('INBOX', raw(`${id}-n`, 'Nuova'), []));
    let ok = false;
    for (let n = 0; n < 40 && !ok; n++) {
      await pause(300);
      ok = objects((await listing(a, '&quick=1')).messages).includes('Nuova');
    }
    expect(ok).toBe(true);
    c.abort();
    cookie = ownCookie;
  });
  it('anche "Da leggere" e le altre cartelle sono pronte prima di aprirle', async () => {
    const id = await fill('filtri');
    const ownCookie = cookie;
    cookie = await ctx.enter('filtri');
    const a = await mailbox('filtri');
    // As soon as it's connected, the server prepares them on its own.
    const unread = async () => listing(a, '&quick=1&unread=1');
    let r = await unread();
    for (let n = 0; n < 40 && !r.stale; n++) {
      await pause(300);
      r = await unread();
    }
    expect(r.stale).toBe(true);
    expect(r.messages.every((m) => !m.seen)).toBe(true);
    // New mail is watched only while someone is connected.
    const page = await events();
    await waitUntil(() => page.l.length > 0);
    await withImap('filtri', (i) => i.append('INBOX', raw(`${id}-u`, 'Mai letta'), []));
    let m = undefined as (typeof r.messages)[number] | undefined;
    for (let n = 0; n < 40 && !m; n++) {
      await pause(300);
      m = (await unread()).messages.find((x) => x.subject === 'Mai letta');
    }
    expect(m).toBeTruthy();
    // As soon as it's read it leaves, without waiting for the list to be redone.
    expect(
      (
        await ctx.inject({
          method: 'POST',
          url: '/api/messages/actions',
          headers: { ...H, cookie },
          payload: JSON.stringify({
            messages: [{ accountId: a, folder: 'INBOX', uid: m!.uid, uidValidity: m!.uidValidity }],
            action: { type: 'seen', value: true },
          }),
        })
      ).statusCode,
    ).toBe(200);
    expect(objects((await unread()).messages)).not.toContain('Mai letta');
    page.close();
    cookie = ownCookie;
  });
  it('una casella lenta non trattiene le altre: i suoi messaggi arrivano con la pagina dopo, tutti e una volta sola', async () => {
    const ownCookie = cookie;
    cookie = await ctx.enter('due');
    for (const n of ['svelta', 'tarda'])
      await withImap(n, async (c) => {
        for (let i = 0; i < 4; i++) await c.append('INBOX', raw(`${n}-${i}`, `${n} ${i}`), []);
      });
    const quick = await mailbox('svelta');
    const delayed = await mailbox('tarda');
    const joined = async (extra: string) => {
      const t = Date.now();
      const r = await ctx.inject({ method: 'GET', url: `/api/messages?${extra}`, headers: { ...H, cookie } });
      expect(r.statusCode, r.body).toBe(200);
      return { ...(JSON.parse(r.body) as ListResponse), ms: Date.now() - t };
    };
    mode.delayed = 1200;
    const single = await joined('fast=1&limit=5');
    expect(single.pending).toEqual([delayed]);
    expect(single.errors).toEqual([]);
    expect(single.ms).toBeLessThan(4000);
    expect(single.messages.map((m) => m.accountId)).toEqual(Array(4).fill(quick));
    // An incomplete list isn't the one to find again at the next opening.
    expect((await joined('quick=1&fast=1&limit=5')).stale).toBeUndefined();
    const pages = [single];
    while (pages.at(-1)!.cursor) pages.push(await joined(`fast=1&limit=5&cursor=${pages.at(-1)!.cursor}`));
    expect(pages[1]!.pending).toEqual([]);
    expect(pages.some((p) => p.reset)).toBe(false);
    const all = pages.flatMap((p) => p.messages.map((m) => m.subject));
    expect(all.sort()).toEqual(['svelta', 'tarda'].flatMap((n) => [0, 1, 2, 3].map((i) => `${n} ${i}`)));
    // Those not in a hurry (refreshes, assistants) wait for all of them.
    const entire = await joined('limit=50');
    expect(entire.pending).toEqual([]);
    expect(entire.messages).toHaveLength(8);
    mode.delayed = 0;
    expect(ctx.journal).toMatch(/casella lenta/);
    cookie = ownCookie;
  }, 90_000);
  it('la pagina dopo è già letta quando ci si arriva, e una ricerca non la prepara', async () => {
    const ownCookie = cookie;
    cookie = await ctx.enter('avanti');
    await withImap('avanti', async (c) => {
      for (let i = 0; i < 9; i++) await c.append('INBOX', raw(`avanti-${i}`, `avanti ${i}`), []);
    });
    const a = await mailbox('avanti');
    // What reads the rows of the messages, not just their numbers.
    const rows = () => commands.filter((c) => /UID FETCH .*BODYSTRUCTURE/.test(c)).length;
    const single = await listing(a, '&limit=3');
    await pause(1500);
    commands = [];
    const two = await listing(a, `&limit=3&cursor=${single.cursor}`);
    expect(two.messages).toHaveLength(3);
    expect(
      commands.filter((c) => /UID FETCH .*BODYSTRUCTURE|HEADER (REFERENCES|IN-REPLY-TO|MESSAGE-ID)/.test(c)),
    ).toEqual([]);
    // Now the third one is being prepared; the same page asked again doesn't prepare it twice.
    await waitUntil(() => rows() > 0);
    await pause(800);
    commands = [];
    await listing(a, `&limit=3&cursor=${single.cursor}`);
    await pause(500);
    expect(commands.filter((c) => /UID FETCH .*BODYSTRUCTURE/.test(c))).toEqual([]);
    const three = await listing(a, `&limit=3&cursor=${two.cursor}`);
    expect(new Set([single, two, three].flatMap((p) => p.messages.map((m) => m.subject))).size).toBe(9);
    cookie = ownCookie;
  });
  it('richieste uguali in fila diventano una sola, e intanto un messaggio si apre senza aspettarle', async () => {
    const ownCookie = cookie;
    cookie = await ctx.enter('tre');
    await fill('tarda');
    const a = await mailbox('tarda');
    const m = (await listing(a)).messages[0]!;
    const open = `/api/message?${new URLSearchParams({ accountId: a, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`;
    expect((await ctx.inject({ method: 'GET', url: open, headers: { ...H, cookie } })).statusCode).toBe(200);
    await pause(1500);
    mode.delayed = 700;
    commands = [];
    // Several devices and several refreshes together: one read running, only one queued.
    const together = Promise.all(Array.from({ length: 8 }, () => listing(a)));
    await pause(100);
    const t = Date.now();
    const folders = ctx.inject({ method: 'GET', url: '/api/folders', headers: { ...H, cookie } });
    expect((await ctx.inject({ method: 'GET', url: open, headers: { ...H, cookie } })).statusCode).toBe(200);
    const openedIn = Date.now() - t;
    const l = await together;
    expect((await folders).statusCode).toBe(200);
    mode.delayed = 0;
    for (const x of l) expect(objects(x.messages)).toEqual(objects(l[0]!.messages));
    expect(commands.filter((c) => /UID FLAGS INTERNALDATE\)/.test(c)).length).toBeLessThanOrEqual(2);
    expect(openedIn).toBeLessThan(5000);
    cookie = ownCookie;
  }, 60_000);
});
