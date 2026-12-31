import crypto from 'node:crypto';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type {
  AccountView,
  Awaited,
  AwayStatus,
  Me,
  OfficeAway,
  OfficeSignature,
  ReadyReplies,
  ReadyReply,
  SettingsImported,
  Signature,
  StarRule,
} from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Ready-made replies, messages waiting for an answer, automatic answers, and settings taken from one server to another. */
const gm = inject('greenmail');
const PW = 'cavallo batteria graffetta';
const [ANNA, BRUNO, CARLA] = ['anna@assente.example', 'bruno@risponde.example', 'carla@risponde.example'];
let ctx: Engine;
let owner = '';
let other = '';
const boxes: Record<string, string> = {};
const day = (n: number) => new Date(Date.now() + n * 86_400_000).toISOString().slice(0, 10);

async function api<T = Record<string, unknown>>(
  method: string,
  url: string,
  body?: unknown,
  cookie = owner,
): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: r.body ? (JSON.parse(r.body) as T) : (null as T) };
}
async function box(email: string, cookie: string): Promise<string> {
  const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: email, password: 'x' });
  const r = await api<AccountView>(
    'POST',
    '/api/accounts',
    {
      name: email,
      displayName: 'Anna Rossi',
      email,
      color: '#112233',
      imap: s(gm.imapPort),
      smtp: s(gm.smtpPort),
      appendSent: false,
    },
    cookie,
  );
  expect(r.status, JSON.stringify(r.json)).toBe(200);
  return r.json.id;
}
async function send(subject: string, extra: object = {}) {
  const f = new FormData();
  f.append(
    'payload',
    JSON.stringify({
      accountId: boxes[ANNA],
      to: `Bruno Bianchi <${BRUNO}>`,
      cc: '',
      bcc: '',
      subject,
      html: '<p>Ciao</p>',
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
    headers: { cookie: owner, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
    payload: Buffer.from(await q.arrayBuffer()),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) as { queued?: { id: string } } };
}
async function imap<T>(user: string, f: (c: ImapFlow) => Promise<T>): Promise<T> {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  await c.connect();
  try {
    return await f(c);
  } finally {
    await c.logout();
  }
}
/** Lands in Anna's inbox. */
const deliver = (from: string, subject: string, head = '') =>
  imap(ANNA, (c) =>
    c.append(
      'INBOX',
      Buffer.from(
        `From: Tizio <${from}>\r\nTo: ${ANNA}\r\nSubject: ${subject}\r\nDate: ${new Date().toUTCString()}\r\nMessage-ID: <${crypto.randomUUID()}@risponde.example>\r\n${head}\r\ntesto\r\n`,
      ),
    ),
  );
const received = (user: string) =>
  imap(user, async (c) => {
    await c.mailboxOpen('INBOX');
    const l = await c.fetchAll('1:*', { source: true, envelope: true }).catch(() => []);
    return l.map((m) => ({ subject: m.envelope!.subject ?? '', source: m.source!.toString() }));
  });
const awaited = async () => (await api<{ messages: Awaited[] }>('GET', '/api/awaited')).json.messages;

beforeAll(async () => {
  ctx = new Engine({ POSTA_DEVELOPMENT: '0', POSTA_REGISTRATION: 'first' });
  await ctx.startUp();
  const r = await ctx.inject({
    method: 'POST',
    url: '/auth/password/register',
    headers: { 'x-posta': '1', 'content-type': 'application/json' },
    payload: JSON.stringify({ username: 'titolare', password: PW, code: /primo utente: (\S+)/.exec(ctx.journal)![1]! }),
  });
  owner = r.cookies[0]!.split(';')[0]!;
  // A cancelled send goes back there.
  await imap(ANNA, (c) => c.mailboxCreate('Drafts').catch(() => undefined));
  boxes[ANNA] = await box(ANNA, owner);
  const i = await api('POST', '/api/users/invites', { note: '' });
  const code = /invito=([\w-]{43})/.exec(JSON.stringify(i.json))![1]!;
  const g = await ctx.inject({
    method: 'POST',
    url: '/auth/invite/accept',
    headers: { 'x-posta': '1', 'content-type': 'application/json' },
    payload: JSON.stringify({ code, username: 'ospite', password: PW }),
  });
  other = g.cookies[0]!.split(';')[0]!;
});
afterAll(() => ctx?.close());

describe('risposte pronte', () => {
  it('le proprie si scrivono ripulite, e ognuno vede solo le sue', async () => {
    const r = await api<ReadyReply>('POST', '/api/replies', {
      name: '  Grazie  mille ',
      html: '<p onclick="x()">Ciao {{destinatario}}</p><script>x()</script>',
    });
    expect(r.json).toMatchObject({ name: 'Grazie mille', html: '<p>Ciao {{destinatario}}</p>' });
    for (const x of [
      { name: '', html: 'x' },
      { name: 'x', html: ' ' },
      { name: 'x', html: '{{password}}' },
    ])
      expect((await api('POST', '/api/replies', x)).status, JSON.stringify(x)).toBe(400);
    expect((await api<ReadyReplies>('GET', '/api/replies', undefined, other)).json).toEqual({ own: [], shared: [] });
    expect((await api('PUT', `/api/replies/${r.json.id}`, { name: 'x', html: 'x' }, other)).status).toBe(404);
    expect((await api('POST', `/api/replies/${r.json.id}/text`, { accountId: boxes[ANNA] }, other)).status).toBe(404);
  });
  it('quelle condivise le scrive chi gestisce, e i dati si compilano da soli', async () => {
    expect((await api('POST', '/api/office/replies', { name: 'x', html: 'x' }, other)).status).toBe(403);
    await api('PUT', '/api/office/people', { people: { [ANNA]: { role: 'Direttrice' } } });
    const r = (
      await api<ReadyReply>('POST', '/api/office/replies', {
        name: 'Offerta',
        html: '<p>Gentile {{recipient}},</p><p>su “{{oggetto}}”</p><p>{{nome}}, {{ruolo}}</p>',
        senders: ['@Assente.example'],
      })
    ).json;
    await api('POST', '/api/office/replies', { name: 'Per altri', html: '<p>x</p>', senders: ['@altrove.example'] });
    const l = (await api<ReadyReplies>('GET', '/api/replies')).json;
    expect(l.shared.map((x) => x.name)).toEqual(['Offerta']);
    expect(l.shared[0]).not.toHaveProperty('senders');
    const t = await api<{ html: string; text: string }>('POST', `/api/replies/${r.id}/text`, {
      accountId: boxes[ANNA],
      to: `Bruno Bianchi <${BRUNO}>, altro@`,
      subject: '',
    });
    expect(t.json.html).toBe('<p>Gentile …,</p><p>su “…”</p><p>Anna Rossi, Direttrice</p>');
    const u = await api<{ text: string }>('POST', `/api/replies/${r.id}/text`, {
      accountId: boxes[ANNA],
      to: `Bruno Bianchi <${BRUNO}>`,
      subject: 'Preventivo',
    });
    expect(u.json.text).toContain('Gentile Bruno Bianchi,');
    expect(u.json.text).toContain('Preventivo');
  });
});

describe('aspetto risposta', () => {
  it('chi risponde toglie l’attesa; una risposta automatica no', async () => {
    expect((await send('Domanda', { awaitUntil: '2020-01-01T00:00:00Z' })).status).toBe(400);
    expect((await send('Domanda', { awaitUntil: new Date(Date.now() + 86_400_000).toISOString() })).status).toBe(200);
    const [w] = await awaited();
    expect(w).toMatchObject({ subject: 'Domanda', late: false, to: [{ address: BRUNO }] });
    const db = ctx.rows('SELECT data FROM awaited');
    expect(Buffer.from(db[0]!.data as Uint8Array).toString('latin1')).not.toMatch(/Domanda|bruno/);
    expect((await api('DELETE', `/api/awaited/${w!.id}`, undefined, other)).status).toBe(404);
    // Someone looks at the mail only with an automatic answer on, or with an open page: here the time passes, and the folders are searched.
    await deliver(BRUNO, 'Re: Domanda', `In-Reply-To: ${w!.messageId}\r\nAuto-Submitted: auto-replied\r\n`);
    await api('PUT', `/api/awaited/${w!.id}`, { until: new Date(Date.now() + 1500).toISOString() });
    await expect.poll(async () => (await awaited())[0]?.late, { timeout: 20_000 }).toBe(true);
    await deliver(BRUNO, 'Re: Domanda', `References: ${w!.messageId}\r\n`);
    await api('PUT', `/api/awaited/${w!.id}`, { until: new Date(Date.now() + 1500).toISOString() });
    await expect.poll(async () => (await awaited()).length, { timeout: 20_000 }).toBe(0);
  });
  it('un messaggio che non parte non aspetta niente', async () => {
    const r = await send('Ripensato', { undoSeconds: 60, awaitUntil: new Date(Date.now() + 86_400_000).toISOString() });
    expect(await awaited()).toHaveLength(1);
    expect((await api('POST', `/api/outbox/${r.json.queued!.id}/cancel`, {})).status).toBe(200);
    expect(await awaited()).toHaveLength(0);
  });
});

describe('risposta automatica', () => {
  const none = { on: true, from: null, until: null, subject: '', text: 'Sono via.\nTorno lunedì <3', accounts: [] };
  it('una volta sola a persona, mai a programmi e liste', async () => {
    expect((await api('PUT', '/api/away', { ...none, text: ' ' })).status).toBe(400);
    expect((await api('PUT', '/api/away', { ...none, accounts: ['altra'] })).status).toBe(404);
    const r = await api<AwayStatus>('PUT', '/api/away', none);
    expect(r.json.active).toEqual([{ accountId: boxes[ANNA], office: false }]);
    await expect.poll(() => ctx.rows('SELECT which FROM away_state').length, { timeout: 20_000 }).toBe(1);
    await deliver('lista@risponde.example', 'Notizie', 'List-Id: <notizie.example>\r\n');
    await deliver('carla@risponde.example', 'Sono via anch’io'.replace('’', "'"), 'Auto-Submitted: auto-replied\r\n');
    await deliver(BRUNO, 'Prima domanda');
    await deliver(BRUNO, 'Seconda domanda');
    const mine = async () => (await received(BRUNO)).filter((m) => m.subject.startsWith('Risposta automatica'));
    await expect.poll(async () => (await mine()).length, { timeout: 30_000 }).toBeGreaterThan(0);
    await new Promise((r) => setTimeout(r, 2000));
    const l = await mine();
    expect(l).toHaveLength(1);
    expect(l[0]!.source).toMatch(/^Auto-Submitted: auto-replied/m);
    expect(l[0]!.source).toContain('&lt;3');
    expect(await received(CARLA)).toEqual([]);
    expect(JSON.stringify(ctx.rows('SELECT who FROM away_told'))).not.toContain('bruno');
  });
  it('chi gestisce la decide per un altro, ma la propria viene prima; finita, non resta niente', async () => {
    const office = [{ email: ANNA.toUpperCase(), away: { ...none, text: 'Anna non lavora più qui', until: day(5) } }];
    expect((await api('PUT', '/api/office/away', { away: office }, other)).status).toBe(403);
    expect((await api('PUT', '/api/office/away', { away: [{ email: '@assente.example', away: none }] })).status).toBe(
      400,
    );
    expect((await api<{ away: OfficeAway[] }>('PUT', '/api/office/away', { away: office })).json.away[0]!.email).toBe(
      ANNA,
    );
    expect((await api<AwayStatus>('GET', '/api/away')).json.active).toEqual([
      { accountId: boxes[ANNA], office: false },
    ]);
    expect((await api<AwayStatus>('PUT', '/api/away', { ...none, on: false })).json.active).toEqual([
      { accountId: boxes[ANNA], office: true },
    ]);
    await api('PUT', '/api/office/away', { away: [] });
    await expect
      .poll(() => ctx.rows('SELECT who FROM away_told').length + ctx.rows('SELECT which FROM away_state').length, {
        timeout: 20_000,
      })
      .toBe(0);
  });
});

describe('impostazioni in un file', () => {
  it('firme, regole, risposte e preferenze passano a un altro, ognuna alla sua casella', async () => {
    const s = (
      await api<Signature>('POST', '/api/signatures', {
        name: 'Lavoro',
        html: '<b>Anna</b>',
        accountId: boxes[ANNA],
        template: false,
        design: null,
      })
    ).json;
    const me = (await api<Me>('GET', '/api/me')).json;
    await api('PUT', '/api/preferences', {
      ...me.preferences,
      theme: 'nord',
      signatureUse: { line: false, photo: 800, boxes: { [boxes[ANNA]!]: { fresh: s.id, reply: '' } } },
    });
    await api('POST', '/api/star-rules', { all: true, conditions: [{ in: 'subject', words: 'fattura' }] });
    await api('POST', '/api/image-domains', { domain: 'example.com' });
    const f = await ctx.inject({ method: 'GET', url: '/api/settings/export', headers: { cookie: owner } });
    expect(f.headers['content-disposition']).toContain('posta-settings-');
    expect(f.body).not.toMatch(/"password"|"imap"/);
    const file = JSON.parse(f.body) as { office?: { signatures: OfficeSignature[] } };
    expect(file.office).toBeDefined();

    expect((await api('POST', '/api/settings/import', { posta: 'altro' }, other)).status).toBe(400);
    expect((await api('POST', '/api/settings/import', { ...file, version: 99 }, other)).status).toBe(400);
    expect((await api<SettingsImported>('POST', '/api/settings/import', file, other)).json).toMatchObject({
      missing: [ANNA],
    });
    const theirs = await box(ANNA, other);
    // Twice: nothing is repeated. What was decided for everybody isn't for who doesn't manage the server.
    for (let n = 0; n < 2; n++)
      expect((await api<SettingsImported>('POST', '/api/settings/import', file, other)).json).toMatchObject({
        missing: [],
        office: 0,
        preferences: true,
        rules: 0,
        replies: 0,
      });
    const signatures = (await api<Signature[]>('GET', '/api/signatures', undefined, other)).json.filter(
      (x) => x.name === 'Lavoro' && x.accountId === theirs,
    );
    expect(signatures).toHaveLength(1);
    const p = (await api<Me>('GET', '/api/me', undefined, other)).json.preferences;
    expect([p.theme, p.signatureUse!.line, p.signatureUse!.boxes[theirs]]).toEqual([
      'nord',
      false,
      { fresh: signatures[0]!.id, reply: '' },
    ]);
    expect((await api<StarRule[]>('GET', '/api/star-rules', undefined, other)).json).toHaveLength(1);
    expect((await api<ReadyReplies>('GET', '/api/replies', undefined, other)).json.own.map((r) => r.name)).toEqual([
      'Grazie mille',
    ]);
    expect((await api('GET', '/api/office/replies', undefined, other)).status).toBe(403);
  });
});
