import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { ListResponse, ServerEvent, StarRule } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Rules that star messages by themselves, and how many starred ones are still unread. */
const gm = inject('greenmail');
const ONE = 'una.regole@example.com';
const TWO = 'due.regole@example.com';
let ctx: Engine;
let cookie = '';
let close = () => {};
const events: ServerEvent[] = [];

async function api<T>(method: string, url: string, body?: unknown) {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', 'content-type': 'application/json' },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
async function withImap<T>(user: string, fn: (c: ImapFlow) => Promise<T>) {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: user, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  await c.connect();
  try {
    return await fn(c);
  } finally {
    await c.logout();
  }
}
const arrives = (
  user: string,
  subject: string,
  text = 'niente',
  flag: string[] = [],
  from = 'Ditta <conti@ditta.example>',
  kind = 'text/plain',
) =>
  withImap(user, (c) =>
    c.append(
      'INBOX',
      Buffer.from(
        `From: ${from}\r\nTo: ${user}\r\nSubject: ${subject}\r\nMessage-ID: <${Math.random()}@example.com>\r\nDate: ${new Date().toUTCString()}\r\nMIME-Version: 1.0\r\nContent-Type: ${kind}; charset=utf-8\r\n\r\n${text}\r\n`,
      ),
      flag,
    ),
  );
const starred = async () =>
  (await api<ListResponse>('GET', '/api/messages?folder=%5CFlagged')).json.messages.map((m) => m.subject).sort();
/** On the mail server, not in what the program remembers. */
const withStar = (user: string) =>
  withImap(user, async (c) => {
    await c.mailboxOpen('INBOX');
    const l: string[] = [];
    for await (const m of c.fetch('1:*', { envelope: true, flags: true }))
      if (m.flags!.has('\\Flagged')) l.push(m.envelope!.subject!);
    return l.sort();
  });
const unread = async () => (await api<{ unread: number }>('GET', '/api/starred/unread')).json.unread;
async function waitUntil<T>(read: () => Promise<T>, expected: T) {
  const end = Date.now() + 15_000;
  for (;;) {
    const v = await read();
    if (JSON.stringify(v) === JSON.stringify(expected) || Date.now() > end) return expect(v).toEqual(expected);
    await new Promise((r) => setTimeout(r, 250));
  }
}
type Outcome = { rules: StarRule[]; starred: number; unreachable: string[] };
const rule = (conditions: StarRule['conditions'], all = true, existing = false) =>
  api<Outcome>('POST', '/api/star-rules', { all, conditions, existing });

describe('regole per le contrassegnate', () => {
  beforeAll(async () => {
    ctx = new Engine();
    await ctx.startUp();
    cookie = await ctx.enter('regole');
    await arrives(ONE, 'Fattura vecchia');
    await arrives(TWO, 'Altro vecchio', 'dentro c’è la fattura');
    for (const [name, email] of [
      ['Una', ONE],
      ['Due', TWO],
    ]) {
      const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: email, password: 'x' });
      expect(
        (
          await api('POST', '/api/accounts', {
            name,
            displayName: name,
            email,
            color: '#123456',
            imap: s(gm.imapPort),
            smtp: s(gm.smtpPort),
            appendSent: false,
          })
        ).status,
      ).toBe(200);
    }
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    ws.on('message', (d) => events.push(JSON.parse(String(d)) as ServerEvent));
    close = () => ws.terminate();
  });
  afterAll(async () => {
    close();
    await ctx?.close();
  });

  it('una regola nuova vale da adesso in poi, in tutte le caselle, e la pagina lo viene a sapere', async () => {
    const r = await rule([{ in: 'subject', words: ' fattur ' }]);
    expect(r.status).toBe(200);
    expect(r.json).toMatchObject({
      starred: 0,
      unreachable: [],
      rules: [{ all: true, conditions: [{ in: 'subject', words: 'fattur' }] }],
    });
    expect(await starred()).toEqual([]);
    events.length = 0;
    await arrives(ONE, 'Le FATTURE di maggio');
    await arrives(TWO, 'Fattura 12');
    await arrives(TWO, 'Manifattura');
    await waitUntil(starred, ['Fattura 12', 'Le FATTURE di maggio']);
    expect(await withStar(TWO)).toEqual(['Fattura 12']);
    expect(events.some((e) => e.type === 'mailbox')).toBe(true);
    expect(await unread()).toBe(2);
  });
  it('combina oggetto, testo e mittente', async () => {
    await rule([
      { in: 'subject', words: 'riunione' },
      { in: 'text', words: 'perché' },
      { in: 'from', words: '@ditta.example' },
    ]);
    await arrives(ONE, 'Riunione uno', '<p>Ecco <b>PERCHE</b> ci vediamo</p>', [], undefined, 'text/html');
    await arrives(ONE, 'Riunione due', 'senza la parola');
    await arrives(ONE, 'Riunione tre', 'ecco perché', [], 'Altri <x@altri.example>');
    await waitUntil(() => withStar(ONE), ['Le FATTURE di maggio', 'Riunione uno']);
  });
  it('ne basta una, e a richiesta vale anche per la posta che c’è già', async () => {
    const r = await rule(
      [
        { in: 'any', words: 'fattura' },
        { in: 'subject', words: 'introvabile' },
      ],
      false,
      true,
    );
    expect(r.json.starred).toBe(2);
    expect(await withStar(ONE)).toEqual(['Fattura vecchia', 'Le FATTURE di maggio', 'Riunione uno']);
    expect(await withStar(TWO)).toEqual(['Altro vecchio', 'Fattura 12']);
    expect(await starred()).toHaveLength(5);
  });
  it('la stella tolta a mano non torna, e quelle lette non si contano', async () => {
    const l = (await api<ListResponse>('GET', '/api/messages?folder=%5CFlagged')).json.messages;
    const perform = (subject: string, action: object) => {
      const { accountId, folder, uid, uidValidity } = l.find((m) => m.subject === subject)!;
      return api('POST', '/api/messages/actions', { messages: [{ accountId, folder, uid, uidValidity }], action });
    };
    await perform('Fattura 12', { type: 'flagged', value: false });
    await perform('Riunione uno', { type: 'seen', value: true });
    expect(await unread()).toBe(3);
    await arrives(TWO, 'Fattura 13');
    await waitUntil(() => withStar(TWO), ['Altro vecchio', 'Fattura 13']);
    expect(await unread()).toBe(4);
  });
  it('tolta la regola non succede più niente; le parole stanno cifrate', async () => {
    const saved = ctx
      .rows('SELECT data FROM star_rules')
      .map((r) => Buffer.from(r.data as Uint8Array).toString('latin1'))
      .join();
    expect(saved.length).toBeGreaterThan(50);
    expect(saved).not.toMatch(/fattur|riunione/);
    for (const { id } of (await api<StarRule[]>('GET', '/api/star-rules')).json)
      await api('DELETE', `/api/star-rules/${id}`);
    expect((await api('GET', '/api/star-rules')).json).toEqual([]);
    await arrives(TWO, 'Fattura 14');
    await new Promise((r) => setTimeout(r, 1500));
    // Starting again later doesn't touch what arrived without rules.
    expect((await rule([{ in: 'subject', words: 'fattura' }])).json.starred).toBe(0);
    await arrives(TWO, 'Fattura 15');
    await waitUntil(() => withStar(TWO), ['Altro vecchio', 'Fattura 13', 'Fattura 15']);
  });
  it('rifiuta regole senza senso, e ognuno vede solo le sue', async () => {
    for (const c of [[], [{ in: 'any', words: 'a' }], Array(11).fill({ in: 'any', words: 'bene' })])
      expect((await rule(c)).status).toBe(400);
    expect((await rule([{ in: 'altrove' as 'any', words: 'bene' }])).status).toBe(400);
    const { id } = (await api<StarRule[]>('GET', '/api/star-rules')).json[0]!;
    const ownCookie = cookie;
    cookie = await ctx.enter('altra');
    expect((await api('GET', '/api/star-rules')).json).toEqual([]);
    await api('DELETE', `/api/star-rules/${id}`);
    cookie = ownCookie;
    expect((await api<StarRule[]>('GET', '/api/star-rules')).json).toHaveLength(1);
  });
});
