import crypto from 'node:crypto';
import { Engine, PIXEL } from './engine.js';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type {
  AccountFolders,
  ActionResult,
  MessageAction,
  AccountView,
  ReadAllResult,
  ComposePayload,
  DraftResult,
  ListResponse,
  MessageDetail,
  MessageSummary,
  SendResult,
  ServerEvent,
} from '../../../webui/shared/types.js';
import { undoPlan } from '../../../webui/web/src/list/swipe.js';

/**
 * End-to-end tests of the HTTP API against a real IMAP/SMTP server (GreenMail, see
 * setup.ts). GreenMail runs with authentication disabled, so any password works and
 * mailboxes are created on first login. All addresses are fake.
 */

const gm = inject('greenmail');
const ALICE = 'alice@example.com';
const BOB = 'bob@example.com';

let ctx: Engine;
let cookie = '';
const accounts: Record<string, AccountView> = {};

function imapClient(user: string) {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  return c;
}

function rawMessage(opts: {
  from: string;
  to: string;
  subject: string;
  date: Date;
  html?: string;
  text?: string;
  id: string;
  headers?: string;
}) {
  const body = opts.html
    ? `Content-Type: text/html; charset=utf-8\r\n\r\n${opts.html}`
    : `Content-Type: text/plain; charset=utf-8\r\n\r\n${opts.text ?? 'hello'}`;
  return Buffer.from(
    `${opts.headers ?? ''}From: ${opts.from}\r\nTo: ${opts.to}\r\nSubject: ${opts.subject}\r\nDate: ${opts.date.toUTCString()}\r\n` +
      `Message-ID: <${opts.id}@example.com>\r\nMIME-Version: 1.0\r\n${body}\r\n`,
  );
}

async function api<T>(
  method: 'GET' | 'POST' | 'PUT' | 'DELETE',
  url: string,
  body?: unknown,
): Promise<{ status: number; json: T }> {
  const res = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body !== undefined ? JSON.stringify(body) : undefined,
  });
  return { status: res.statusCode, json: res.body ? (JSON.parse(res.body) as T) : (undefined as T) };
}

async function multipart<T>(
  url: string,
  payload: ComposePayload,
  files: { name: string; type: string; data: string }[] = [],
) {
  const form = new FormData();
  form.append('payload', JSON.stringify(payload));
  for (const f of files) form.append('files', new Blob([f.data], { type: f.type }), f.name);
  const req = new Request('http://localhost/', { method: 'POST', body: form });
  const res = await ctx.inject({
    method: 'POST',
    url,
    headers: { cookie, 'x-posta': '1', 'content-type': req.headers.get('content-type')! },
    payload: Buffer.from(await req.arrayBuffer()),
  });
  return { status: res.statusCode, json: JSON.parse(res.body) as T };
}

function accountInput(email: string, name: string, color: string) {
  const server = (port: number) => ({
    host: gm.host,
    port,
    tls: 'none' as const,
    user: email,
    password: 'test-password',
  });
  return {
    name,
    displayName: name,
    email,
    color,
    imap: server(gm.imapPort),
    smtp: server(gm.smtpPort),
    appendSent: true,
  };
}

function compose(accountId: string, over: Partial<ComposePayload>): ComposePayload {
  return {
    accountId,
    to: '',
    cc: '',
    bcc: '',
    subject: '',
    html: '',
    inReplyTo: null,
    references: [],
    forwardFrom: null,
    replaceDraft: null,
    answering: null,
    ...over,
  };
}

async function listAll(query: string): Promise<MessageSummary[]> {
  const out: MessageSummary[] = [];
  let cursor: string | null = null;
  for (let i = 0; i < 20; i++) {
    const res: { json: ListResponse } = await api<ListResponse>(
      'GET',
      `/api/messages?${query}${cursor ? `&cursor=${cursor}` : ''}`,
    );
    out.push(...res.json.messages);
    cursor = res.json.cursor;
    if (!cursor) break;
  }
  return out;
}

const until = async (fn: () => Promise<boolean>, ms = 15_000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await fn()) return true;
    await new Promise((r) => setTimeout(r, 300));
  }
  return false;
};

beforeAll(async () => {
  ctx = new Engine();
  await ctx.startUp();
  cookie = await ctx.enter();
  // External images are blocked by default: here we see what gets blocked and who may load them.
  const { preferences } = (await api<{ preferences: Record<string, unknown> }>('GET', '/api/me')).json;
  expect(preferences.alwaysShowImages).toBe(false);
  expect((await api('PUT', '/api/preferences', { ...preferences, alwaysShowImages: false })).status).toBe(200);

  // Seed: special folders for alice, and messages with distinct dates for both users.
  const a = imapClient(ALICE);
  await a.connect();
  for (const f of ['Sent', 'Drafts', 'Trash', 'Archive']) await a.mailboxCreate(f).catch(() => undefined);
  const base = Date.UTC(2026, 0, 10, 12);
  await a.append(
    'INBOX',
    rawMessage({ from: BOB, to: ALICE, subject: 'A1 oldest', date: new Date(base), id: 'a1', text: 'first message' }),
    [],
    new Date(base),
  );
  await a.append(
    'INBOX',
    rawMessage({
      from: BOB,
      to: ALICE,
      subject: 'A2 middle',
      date: new Date(base + 2 * 3600e3),
      id: 'a2',
      text: 'needle in haystack',
    }),
    ['\\Seen'],
    new Date(base + 2 * 3600e3),
  );
  await a.append(
    'INBOX',
    rawMessage({
      from: BOB,
      to: ALICE,
      subject: 'A3 newest html',
      date: new Date(base + 4 * 3600e3),
      id: 'a3',
      html: '<p onclick="steal()">Hello <b>Alice</b></p><img src="https://cdn.example.com/foto.png" width="600"><img src="https://img.example.com/9f3"><img src="https://tracker.example.com/pixel.gif"><div style="display:none"><img src="https://nascosta.example.com/9f3" width="600"></div><img src="https://x.awstrack.me/I0/1" width="1" height="1"><script>evil()</script>',
    }),
    [],
    new Date(base + 4 * 3600e3),
  );
  await a.logout();
  const b = imapClient(BOB);
  await b.connect();
  for (const f of ['Sent', 'Drafts', 'Trash']) await b.mailboxCreate(f).catch(() => undefined);
  await b.append(
    'INBOX',
    rawMessage({ from: ALICE, to: BOB, subject: 'B1', date: new Date(base + 1 * 3600e3), id: 'b1' }),
    [],
    new Date(base + 1 * 3600e3),
  );
  await b.append(
    'INBOX',
    rawMessage({ from: ALICE, to: BOB, subject: 'B2', date: new Date(base + 3 * 3600e3), id: 'b2' }),
    [],
    new Date(base + 3 * 3600e3),
  );
  await b.logout();
});

afterAll(async () => {
  await ctx?.close();
});

describe('accounts', () => {
  it('rejects unauthenticated and CSRF-less requests', async () => {
    expect((await ctx.inject({ method: 'GET', url: '/api/accounts' })).statusCode).toBe(401);
    const res = await ctx.inject({
      method: 'POST',
      url: '/api/accounts',
      headers: { cookie, 'content-type': 'application/json' },
      payload: '{}',
    });
    expect(res.statusCode).toBe(403);
  });

  it('tests the connection on save and refuses unreachable servers', async () => {
    const bad = accountInput(ALICE, 'Broken', '#ff0000');
    bad.imap.port = 1; // nothing listens there
    const res = await api<{ error: string }>('POST', '/api/accounts', bad);
    expect(res.status).toBe(502);
    expect(res.json.error).toMatch(/impossibile collegarsi/);
  });

  it('adds two accounts and never returns passwords', async () => {
    const r1 = await api<AccountView>('POST', '/api/accounts', accountInput(ALICE, 'Alice', '#3366ff'));
    expect(r1.status).toBe(200);
    const r2 = await api<AccountView>('POST', '/api/accounts', accountInput(BOB, 'Bob', '#22aa66'));
    expect(r2.status).toBe(200);
    accounts.alice = r1.json;
    accounts.bob = r2.json;
    const list = await api<AccountView[]>('GET', '/api/accounts');
    expect(list.json).toHaveLength(2);
    expect(JSON.stringify(list.json)).not.toContain('test-password');
  });
});

describe('folders', () => {
  it('lists folders with unread counts and detects special-use folders by name', async () => {
    const res = await api<AccountFolders[]>('GET', '/api/folders');
    const alice = res.json.find((f) => f.accountId === accounts.alice!.id)!;
    expect(alice.error).toBeUndefined();
    const inbox = alice.folders.find((f) => f.specialUse === 'inbox')!;
    expect(inbox.unread).toBe(2);
    expect(inbox.total).toBe(3);
    const uses = Object.fromEntries(alice.folders.map((f) => [f.specialUse, f.path]));
    expect(uses).toMatchObject({ sent: 'Sent', drafts: 'Drafts', trash: 'Trash', archive: 'Archive' });
  });
});

describe('unified inbox', () => {
  it('merges all accounts by date across pages without gaps or duplicates', async () => {
    const all = await listAll('limit=2');
    expect(all.map((m) => m.subject)).toEqual(['A3 newest html', 'B2', 'A2 middle', 'B1', 'A1 oldest']);
    expect(new Set(all.map((m) => `${m.accountId}:${m.uid}`)).size).toBe(5);
  });

  it('includes flags, snippets and account ids', async () => {
    const all = await listAll('limit=50');
    const a2 = all.find((m) => m.subject === 'A2 middle')!;
    expect(a2.seen).toBe(true);
    expect(a2.accountId).toBe(accounts.alice!.id);
    expect(a2.snippet).toBe('needle in haystack');
    const a3 = all.find((m) => m.subject === 'A3 newest html')!;
    expect(a3.snippet).toBe('Hello Alice');
    expect(a3.seen).toBe(false);
  });

  it('paginates a single folder', async () => {
    const all = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&limit=1`);
    expect(all.map((m) => m.subject)).toEqual(['A3 newest html', 'A2 middle', 'A1 oldest']);
  });

  it('searches with multi-word queries (falls back when the server rejects parts of the query)', async () => {
    const res = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=${encodeURIComponent('newest html')}`);
    expect(res.map((m) => m.subject)).toEqual(['A3 newest html']);
  });

  it('searches server-side in a folder and across accounts', async () => {
    const inFolder = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=needle`);
    expect(inFolder.map((m) => m.subject)).toEqual(['A2 middle']);
    const unified = await listAll('q=B2');
    expect(unified.map((m) => m.subject)).toEqual(['B2']);
  });

  it('"casella:" searches a single mailbox, alone or with the other filters', async () => {
    const { alice, bob } = accounts;
    const search = async (q: string, other = '') =>
      (await listAll(`${other}q=${encodeURIComponent(q)}`)).map((m) => m.accountId);
    const mailboxIds = new Set((await listAll('')).map((m) => m.accountId));
    expect(mailboxIds.size).toBeGreaterThan(1);
    for (const q of [`casella:${bob!.email}`, `mailbox: ${bob!.email.toUpperCase()}`])
      expect(new Set(await search(q)), q).toEqual(new Set([bob!.id]));
    expect(await search(`B2 casella:${bob!.email}`)).toEqual([bob!.id]);
    expect(await search(`oggetto:B2 postfach:${bob!.email}`, 'fast=1&')).toEqual([bob!.id]);
    expect(await search(`B2 casella:${alice!.email}`)).toEqual([]);
    expect(await search('casella:nessuna')).toEqual([]);
    expect(await search(`casella:${bob!.email}`, `accountId=${alice!.id}&folder=INBOX&`)).toEqual([]);
  });
});

describe('reading', () => {
  it('hands out a message to keep on the device without taking it as opened', async () => {
    const [msg] = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=newest`);
    const q = `accountId=${msg!.accountId}&folder=INBOX&uid=${msg!.uid}&uidValidity=${msg!.uidValidity}`;
    // Not even for whoever wants to see images always: the sender would think it was read.
    const { preferences } = (await api<{ preferences: Record<string, unknown> }>('GET', '/api/me')).json;
    await api('PUT', '/api/preferences', { ...preferences, alwaysShowImages: true });
    const d = (await api<MessageDetail>('GET', `/api/offline/message?${q}`)).json;
    await api('PUT', '/api/preferences', preferences);
    expect(d.html).toContain('Hello <b>Alice</b>');
    expect(d.remoteContentLoaded).toBe(false);
    expect(d.html).not.toMatch(/(tracker|img|cdn|nascosta)\.example\.com/);
    expect((await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=newest`))[0]!.seen).toBe(false);
    expect((await api('GET', `/api/offline/message?${q.replace(/uid=\d+/, 'uid=99999')}`)).status).toBe(404);
  });

  it('returns sanitized HTML with remote content blocked by default', async () => {
    const [msg] = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=newest`);
    const q = `accountId=${msg!.accountId}&folder=INBOX&uid=${msg!.uid}&uidValidity=${msg!.uidValidity}`;
    const d = (await api<MessageDetail>('GET', `/api/message?${q}`)).json;
    expect(d.html).toContain('Hello <b>Alice</b>');
    expect(d.html).not.toMatch(/onclick|script|(tracker|img|cdn|nascosta)\.example\.com/);
    expect(d.remoteContentBlocked).toBe(2);
    // Reading does not implicitly mark as read (BODY.PEEK).
    const again = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=newest`);
    expect(again[0]!.seen).toBe(false);

    // With remote content allowed the server fetches images itself and inlines them; the browser
    // never gets a network URL. This fake tracker host can't be fetched, so it becomes a
    // placeholder and is reported as not loaded.
    const withImages = (await api<MessageDetail>('GET', `/api/message?${q}&remote=1`)).json;
    expect(withImages.remoteContentLoaded).toBe(true);
    expect(withImages.html).not.toMatch(/https?:\/\/|\/api\//);
    expect(withImages.remoteContentBlocked).toBe(1);

    // Tracking pixels are announced and not downloaded even with images on, as long as blocking is on.
    const { preferences } = (await api<{ preferences: Record<string, unknown> }>('GET', '/api/me')).json;
    expect(preferences.blockTrackers).toBe(true);
    // What says nothing about itself is only recognised after loading it, and then we say so.
    for (const [x, passed] of [
      [d, []],
      [withImages, ['img.example.com']],
    ] as const)
      expect(x.trackers).toEqual({
        count: 3,
        names: ['Amazon', 'nascosta.example.com', 'tracker.example.com'],
        blocked: true,
        passed,
        allowedBy: null,
      });
    await api('PUT', '/api/preferences', { ...preferences, blockTrackers: false });
    const allowed = (await api<MessageDetail>('GET', `/api/message?${q}&remote=1`)).json;
    expect([allowed.trackers!.blocked, allowed.remoteContentBlocked]).toEqual([false, 4]);
    await api('PUT', '/api/preferences', preferences);

    // Just once, or always: for an address or a domain.
    const pixel = async (x = '') => (await api<MessageDetail>('GET', `/api/message?${q}&remote=1${x}`)).json.trackers!;
    expect(await pixel('&pixel=1')).toMatchObject({ blocked: false, allowedBy: null });
    expect((await pixel()).blocked).toBe(true);
    const from = d.from[0]!.address.toLowerCase();
    for (const who of [from, from.split('@')[1]!]) {
      expect((await api('POST', '/api/pixel-allowed', { who })).json).toEqual([who]);
      expect(await pixel()).toMatchObject({ blocked: false, allowedBy: who });
      expect((await api('DELETE', `/api/pixel-allowed/${encodeURIComponent(who)}`)).json).toEqual([]);
      expect(await pixel()).toMatchObject({ blocked: true, allowedBy: null });
    }

    // The old image proxy endpoint is gone.
    expect((await ctx.inject({ method: 'GET', url: '/api/proxy/image?u=x', headers: { cookie } })).statusCode).toBe(
      404,
    );
  });

  it('reports a stale UIDVALIDITY as 409', async () => {
    const [msg] = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=newest`);
    const res = await api<{ stale: boolean }>(
      'GET',
      `/api/message?accountId=${msg!.accountId}&folder=INBOX&uid=${msg!.uid}&uidValidity=1`,
    );
    expect(res.status).toBe(409);
    expect(res.json.stale).toBe(true);
  });

  it("does not let one user see or touch another user's accounts", async () => {
    const malloryCookie = await ctx.enter('mallory');
    const as = (method: 'GET' | 'POST' | 'DELETE', url: string, body?: unknown) =>
      ctx.inject({
        method,
        url,
        headers: { cookie: malloryCookie, 'x-posta': '1', ...(body ? { 'content-type': 'application/json' } : {}) },
        payload: body ? JSON.stringify(body) : undefined,
      });
    const [msg] = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&limit=1`);
    const aliceId = accounts.alice!.id;
    expect(JSON.parse((await as('GET', '/api/accounts')).body)).toEqual([]);
    expect(JSON.parse((await as('GET', '/api/messages?limit=5')).body).messages).toEqual([]);
    expect((await as('GET', `/api/messages?accountId=${aliceId}&folder=INBOX`)).statusCode).toBe(404);
    expect(
      (
        await as(
          'GET',
          `/api/message?accountId=${aliceId}&folder=INBOX&uid=${msg!.uid}&uidValidity=${msg!.uidValidity}`,
        )
      ).statusCode,
    ).toBe(404);
    expect(
      (
        await as('POST', '/api/messages/actions', {
          messages: [{ accountId: aliceId, folder: 'INBOX', uid: msg!.uid, uidValidity: msg!.uidValidity }],
          action: { type: 'delete' },
        })
      ).statusCode,
    ).toBe(404);
    expect((await as('DELETE', `/api/accounts/${aliceId}`)).statusCode).toBe(404);
    expect((await api<AccountView[]>('GET', '/api/accounts')).json).toHaveLength(2);
  });
});

describe('actions', () => {
  const ref = (m: MessageSummary) => ({
    accountId: m.accountId,
    folder: m.folder,
    uid: m.uid,
    uidValidity: m.uidValidity,
  });

  it('marks read/unread and flags multiple messages', async () => {
    const msgs = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX`);
    expect(
      (await api('POST', '/api/messages/actions', { messages: msgs.map(ref), action: { type: 'seen', value: true } }))
        .status,
    ).toBe(200);
    await api('POST', '/api/messages/actions', { messages: [ref(msgs[0]!)], action: { type: 'flagged', value: true } });
    const after = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX`);
    expect(after.every((m) => m.seen)).toBe(true);
    expect(after[0]!.flagged).toBe(true);
    await api('POST', '/api/messages/actions', { messages: [ref(msgs[2]!)], action: { type: 'seen', value: false } });
    const folders = (await api<AccountFolders[]>('GET', '/api/folders')).json.find(
      (f) => f.accountId === accounts.alice!.id,
    )!;
    expect(folders.folders.find((f) => f.path === 'INBOX')!.unread).toBe(1);
  });

  it('archives, deletes to Trash, and only expunges from Trash', async () => {
    const id = accounts.alice!.id;
    const inbox = await listAll(`accountId=${id}&folder=INBOX`);
    const oldest = inbox.find((m) => m.subject === 'A1 oldest')!;
    const middle = inbox.find((m) => m.subject === 'A2 middle')!;
    expect(
      (await api('POST', '/api/messages/actions', { messages: [ref(oldest)], action: { type: 'archive' } })).status,
    ).toBe(200);
    expect((await listAll(`accountId=${id}&folder=Archive`)).map((m) => m.subject)).toEqual(['A1 oldest']);

    await api('POST', '/api/messages/actions', { messages: [ref(middle)], action: { type: 'delete' } });
    const trash = await listAll(`accountId=${id}&folder=Trash`);
    expect(trash.map((m) => m.subject)).toEqual(['A2 middle']);
    expect((await listAll(`accountId=${id}&folder=INBOX`)).map((m) => m.subject)).toEqual(['A3 newest html']);

    await api('POST', '/api/messages/actions', { messages: [ref(trash[0]!)], action: { type: 'delete' } });
    expect(await listAll(`accountId=${id}&folder=Trash`)).toEqual([]);
  });

  it('moves to an arbitrary folder', async () => {
    const id = accounts.bob!.id;
    const [b] = await listAll(`accountId=${id}&folder=INBOX&q=B1`);
    await api('POST', '/api/messages/actions', { messages: [ref(b!)], action: { type: 'move', destination: 'Trash' } });
    expect((await listAll(`accountId=${id}&folder=Trash`)).map((m) => m.subject)).toEqual(['B1']);
  });
});

describe('compose', () => {
  it('sends with attachments, appends to Sent and delivers', async () => {
    const res = await multipart<SendResult>(
      '/api/send',
      compose(accounts.alice!.id, {
        to: `Bob <${BOB}>`,
        subject: 'Report attached',
        html: '<p>Here is the <b>report</b>.</p>',
      }),
      [{ name: 'report.txt', type: 'text/plain', data: 'quarterly numbers' }],
    );
    expect(res.status).toBe(200);
    expect(res.json.savedToSent).toBe(true);
    expect(res.json.warning).toBeNull();

    const sent = await listAll(`accountId=${accounts.alice!.id}&folder=Sent`);
    expect(sent.map((m) => m.subject)).toEqual(['Report attached']);
    expect(sent[0]!.hasAttachments).toBe(true);

    let delivered: MessageSummary | undefined;
    await until(async () => {
      delivered = (await listAll(`accountId=${accounts.bob!.id}&folder=INBOX&q=Report`))[0];
      return !!delivered;
    });
    expect(delivered).toBeDefined();
    const d = (
      await api<MessageDetail>(
        'GET',
        `/api/message?accountId=${delivered!.accountId}&folder=INBOX&uid=${delivered!.uid}&uidValidity=${delivered!.uidValidity}`,
      )
    ).json;
    expect(d.text).toContain('Here is the report.');
    expect(d.attachments.map((a) => a.filename)).toEqual(['report.txt']);

    const att = await ctx.inject({
      method: 'GET',
      url: `/api/attachment?accountId=${d.accountId}&folder=INBOX&uid=${d.uid}&uidValidity=${d.uidValidity}&index=${d.attachments[0]!.index}`,
      headers: { cookie },
    });
    expect(att.body).toBe('quarterly numbers');
    expect(att.headers['content-disposition']).toContain('attachment');
    expect(att.headers['content-type']).toBe('application/octet-stream');

    // Recipients are remembered for autocomplete.
    const rec = await api<{ address: string }[]>('GET', '/api/recipients?q=bob');
    expect(rec.json.map((r) => r.address)).toContain(BOB);
  });

  it('finds the one-time code of a message', async () => {
    const c = imapClient(BOB);
    await c.connect();
    await c.append(
      'INBOX',
      rawMessage({
        from: ALICE,
        to: BOB,
        subject: 'Verify your device',
        date: new Date(),
        id: 'codice',
        html: '<p>Your verification code:</p><h1>048 213</h1>',
      }),
      ['\\Seen'],
    );
    await c.logout();
    const l = (await api<ListResponse>('GET', `/api/messages?accountId=${accounts.bob!.id}&folder=INBOX&fresh=1`)).json
      .messages;
    const read = async (subject: string) => {
      const m = l.find((x) => x.subject === subject)!;
      return (
        await api<MessageDetail>(
          'GET',
          `/api/message?accountId=${m.accountId}&folder=INBOX&uid=${m.uid}&uidValidity=${m.uidValidity}`,
        )
      ).json.code;
    };
    expect(await read('Verify your device')).toBe('048213');
    expect(await read('B2')).toBeUndefined();
  });

  it('forwards original attachments and marks the replied message answered', async () => {
    const [orig] = await listAll(`accountId=${accounts.bob!.id}&folder=INBOX&q=Report`);
    const detail = (
      await api<MessageDetail>(
        'GET',
        `/api/message?accountId=${orig!.accountId}&folder=INBOX&uid=${orig!.uid}&uidValidity=${orig!.uidValidity}`,
      )
    ).json;
    const origRef = { accountId: orig!.accountId, folder: 'INBOX', uid: orig!.uid, uidValidity: orig!.uidValidity };
    const res = await multipart<SendResult>(
      '/api/send',
      compose(accounts.bob!.id, {
        to: ALICE,
        subject: 'Fwd: Report attached',
        html: '<p>FYI</p>',
        forwardFrom: { ...origRef, indices: detail.attachments.map((a) => a.index) },
        answering: origRef,
        inReplyTo: detail.messageId,
      }),
    );
    expect(res.status).toBe(200);
    const sent = await listAll(`accountId=${accounts.bob!.id}&folder=Sent`);
    expect(sent[0]!.subject).toBe('Fwd: Report attached');
    expect(sent[0]!.hasAttachments).toBe(true);
    const after = await listAll(`accountId=${accounts.bob!.id}&folder=INBOX&q=Report`);
    expect(after[0]!.answered).toBe(true);
  });

  it('saves and replaces drafts in the Drafts folder', async () => {
    const id = accounts.alice!.id;
    const first = await multipart<DraftResult>(
      '/api/drafts',
      compose(id, { to: BOB, bcc: 'hidden@example.com', subject: 'Draft v1', html: '<p>wip</p>' }),
    );
    expect(first.status).toBe(200);
    let drafts = await listAll(`accountId=${id}&folder=Drafts`);
    expect(drafts.map((m) => m.subject)).toEqual(['Draft v1']);
    expect(drafts[0]!.draft).toBe(true);
    const replaceDraft = first.json.draft ?? {
      accountId: id,
      folder: 'Drafts',
      uid: drafts[0]!.uid,
      uidValidity: drafts[0]!.uidValidity,
    };
    const second = await multipart<DraftResult>(
      '/api/drafts',
      compose(id, { to: BOB, subject: 'Draft v2', html: '<p>more</p>', replaceDraft }),
    );
    expect(second.status).toBe(200);
    drafts = await listAll(`accountId=${id}&folder=Drafts`);
    expect(drafts.map((m) => m.subject)).toEqual(['Draft v2']);
  });

  it('validates recipients', async () => {
    const res = await multipart<{ error: string }>(
      '/api/send',
      compose(accounts.alice!.id, { to: 'not an address', subject: 'x', html: 'x' }),
    );
    expect(res.status).toBe(400);
  });
});

describe('UIDVALIDITY changes', () => {
  it('tells the client to reset when a folder is recreated', async () => {
    const id = accounts.alice!.id;
    const c = imapClient(ALICE);
    await c.connect();
    await c.mailboxCreate('Recreated');
    for (let i = 0; i < 3; i++) {
      await c.append(
        'Recreated',
        rawMessage({ from: BOB, to: ALICE, subject: `R${i}`, date: new Date(), id: `r${i}` }),
      );
    }
    const page1 = (await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=Recreated&limit=1`)).json;
    expect(page1.cursor).not.toBeNull();
    await c.mailboxDelete('Recreated');
    // GreenMail derives UIDVALIDITY from the clock in seconds.
    await new Promise((r) => setTimeout(r, 1100));
    await c.mailboxCreate('Recreated');
    await c.append('Recreated', rawMessage({ from: BOB, to: ALICE, subject: 'new', date: new Date(), id: 'rn' }));
    await c.logout();
    const page2 = (
      await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=Recreated&limit=1&cursor=${page1.cursor}`)
    ).json;
    expect(page2.reset).toBe(true);
  });
});

describe('live updates', () => {
  it('pushes a mailbox event over the WebSocket when new mail arrives', async () => {
    const events: ServerEvent[] = [];
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    ws.on('message', (data) => events.push(JSON.parse(String(data)) as ServerEvent));
    // Give the watcher time to connect and enter IDLE.
    await new Promise((r) => setTimeout(r, 2000));
    const c = imapClient(ALICE);
    await c.connect();
    await c.append('INBOX', rawMessage({ from: BOB, to: ALICE, subject: 'Live', date: new Date(), id: 'live' }));
    await c.logout();
    const got = await until(
      async () => events.some((e) => e.type === 'mailbox' && e.accountId === accounts.alice!.id),
      20_000,
    );
    ws.terminate();
    expect(got).toBe(true);
  });

  it('rejects WebSockets from other origins', async () => {
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: 'https://evil.example.com' } });
    const code = await new Promise<number>((resolve) => ws.on('close', (c) => resolve(c)));
    expect(code).toBe(4401);
  });
});

describe('undo and the Archive fallback', () => {
  const toRef = (m: MessageSummary) => ({
    accountId: m.accountId,
    folder: m.folder,
    uid: m.uid,
    uidValidity: m.uidValidity,
  });
  const seed = async (user: string, subject: string) => {
    const c = imapClient(user);
    await c.connect();
    await c.append(
      'INBOX',
      rawMessage({ from: BOB, to: user, subject, date: new Date(), id: subject.replace(/\W/g, '') }),
    );
    await c.logout();
  };
  /** Run an action, then undo it exactly the way the web client does. */
  const actAndUndo = async (m: MessageSummary, action: MessageAction) => {
    const res = await api<ActionResult>('POST', '/api/messages/actions', { messages: [toRef(m)], action });
    expect(res.status).toBe(200);
    const plan = undoPlan(action, [toRef(m)], res.json, () => (action.type === 'seen' ? m.seen : m.flagged));
    expect(plan).not.toBeNull();
    for (const step of plan!) {
      expect((await api('POST', '/api/messages/actions', { messages: step.refs, action: step.action })).status).toBe(
        200,
      );
    }
    return res.json;
  };

  it('undoes archive: the message returns to INBOX', async () => {
    const id = accounts.alice!.id;
    await seed(ALICE, 'Undo archive');
    const [m] = await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Undo archive')}`);
    const res = await actAndUndo(m!, { type: 'archive' });
    expect(res.undo[0]).toMatchObject({ accountId: id, folder: 'Archive', restoreTo: 'INBOX' });
    expect(
      (await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Undo archive')}`)).map((x) => x.subject),
    ).toEqual(['Undo archive']);
    expect(await listAll(`accountId=${id}&folder=Archive&q=${encodeURIComponent('Undo archive')}`)).toEqual([]);
  });

  it('undoes delete: the message comes back out of Trash', async () => {
    const id = accounts.alice!.id;
    await seed(ALICE, 'Undo delete');
    const [m] = await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Undo delete')}`);
    const res = await actAndUndo(m!, { type: 'delete' });
    expect(res.permanent).toBe(false);
    expect(res.undo[0]!.folder).toBe('Trash');
    expect(
      (await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Undo delete')}`)).map((x) => x.subject),
    ).toEqual(['Undo delete']);
    expect(await listAll(`accountId=${id}&folder=Trash&q=${encodeURIComponent('Undo delete')}`)).toEqual([]);
  });

  it('undoes read/flag changes', async () => {
    const id = accounts.alice!.id;
    await seed(ALICE, 'Undo flag');
    const [m] = await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Undo flag')}`);
    expect(m!.flagged).toBe(false);
    await actAndUndo(m!, { type: 'flagged', value: true });
    expect((await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Undo flag')}`))[0]!.flagged).toBe(
      false,
    );
  });

  it('reports permanent deletion from Trash as not undoable', async () => {
    const id = accounts.alice!.id;
    await seed(ALICE, 'Gone for good');
    const [m] = await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Gone for good')}`);
    await api('POST', '/api/messages/actions', { messages: [toRef(m!)], action: { type: 'delete' } });
    const [inTrash] = await listAll(`accountId=${id}&folder=Trash&q=${encodeURIComponent('Gone for good')}`);
    const res = await api<ActionResult>('POST', '/api/messages/actions', {
      messages: [toRef(inTrash!)],
      action: { type: 'delete' },
    });
    expect(res.json.permanent).toBe(true);
    expect(undoPlan({ type: 'delete' }, [toRef(inTrash!)], res.json, () => undefined)).toBeNull();
  });

  it('creates an Archive folder for an account that has none, and archive is undoable', async () => {
    const id = accounts.bob!.id;
    const before = (await api<AccountFolders[]>('GET', '/api/folders')).json.find((f) => f.accountId === id)!;
    expect(before.folders.some((f) => f.specialUse === 'archive')).toBe(false);
    await seed(BOB, 'Bob archive');
    const [m] = await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Bob archive')}`);
    const res = await api<ActionResult>('POST', '/api/messages/actions', {
      messages: [toRef(m!)],
      action: { type: 'archive' },
    });
    expect(res.status).toBe(200);
    expect(res.json.createdFolders).toEqual(['Archive']);
    const after = (await api<AccountFolders[]>('GET', '/api/folders')).json.find((f) => f.accountId === id)!;
    expect(after.folders.find((f) => f.specialUse === 'archive')?.path).toBe('Archive');
    expect((await listAll(`accountId=${id}&folder=Archive`)).map((x) => x.subject)).toEqual(['Bob archive']);
    // A second archive reuses the folder instead of creating another.
    await seed(BOB, 'Bob archive 2');
    const [m2] = await listAll(`accountId=${id}&folder=INBOX&q=${encodeURIComponent('Bob archive 2')}`);
    const res2 = await api<ActionResult>('POST', '/api/messages/actions', {
      messages: [toRef(m2!)],
      action: { type: 'archive' },
    });
    expect(res2.json.createdFolders).toEqual([]);
  });

  it('stores swipe preferences and rejects unknown actions', async () => {
    // What is missing from a PUT goes back to its default (images on, too): the previous choices are put back at the end.
    const { preferences } = (await api<{ preferences: Record<string, unknown> }>('GET', '/api/me')).json;
    const ok = await api('PUT', '/api/preferences', {
      theme: 'dark',
      pageSize: 50,
      markReadOnOpen: true,
      swipeLeft: 'toggleRead',
      swipeRight: 'none',
    });
    expect(ok.status).toBe(200);
    expect((await api<{ preferences: Record<string, unknown> }>('GET', '/api/me')).json.preferences).toMatchObject({
      swipeLeft: 'toggleRead',
      swipeRight: 'none',
    });
    const bad = await api('PUT', '/api/preferences', {
      theme: 'dark',
      pageSize: 50,
      markReadOnOpen: true,
      swipeLeft: 'explode',
      swipeRight: 'none',
    });
    expect(bad.status).toBe(400);
    expect((await api('PUT', '/api/preferences', preferences)).status).toBe(200);
  });
});

describe('unread only', () => {
  const seed = async (user: string, subject: string, seen: boolean) => {
    const c = imapClient(user);
    await c.connect();
    await c.append(
      'INBOX',
      rawMessage({ from: BOB, to: user, subject, date: new Date(), id: subject.replace(/\W/g, '') }),
      seen ? ['\\Seen'] : [],
    );
    await c.logout();
  };

  it('filters on the server across all accounts, pages without gaps, and combines with a query', async () => {
    await seed(ALICE, 'Fresh alpha', false);
    await seed(ALICE, 'Old alpha', true);
    await seed(BOB, 'Fresh beta', false);
    await seed(BOB, 'Old beta', true);

    const all = await listAll('unread=1&limit=50');
    expect(all.length).toBeGreaterThanOrEqual(2);
    expect(all.every((m) => !m.seen)).toBe(true);
    expect(new Set(all.map((m) => m.accountId))).toEqual(new Set([accounts.alice!.id, accounts.bob!.id]));
    const subjects = all.map((m) => m.subject);
    expect(subjects).toEqual(expect.arrayContaining(['Fresh alpha', 'Fresh beta']));
    expect(subjects).not.toEqual(expect.arrayContaining(['Old alpha']));
    expect(subjects).not.toContain('Old beta');

    // Paging one message at a time yields exactly the same list.
    const paged = await listAll('unread=1&limit=1');
    expect(paged.map((m) => `${m.accountId}:${m.uid}`)).toEqual(all.map((m) => `${m.accountId}:${m.uid}`));

    // Unread + query, in a single folder and in the unified view.
    const q = encodeURIComponent('alpha');
    expect(
      (await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&unread=1&q=${q}`)).map((m) => m.subject),
    ).toEqual(['Fresh alpha']);
    expect((await listAll(`unread=1&q=${encodeURIComponent('Fresh')}`)).map((m) => m.subject).sort()).toEqual([
      'Fresh alpha',
      'Fresh beta',
    ]);

    // Once read, the server no longer returns it (the client keeps it on screen until the view changes).
    const fresh = all.find((m) => m.subject === 'Fresh alpha')!;
    await api('POST', '/api/messages/actions', {
      messages: [{ accountId: fresh.accountId, folder: fresh.folder, uid: fresh.uid, uidValidity: fresh.uidValidity }],
      action: { type: 'seen', value: true },
    });
    expect((await listAll('unread=1')).map((m) => m.subject)).not.toContain('Fresh alpha');
  });
});

describe('sembra spam', () => {
  const ref = (m: MessageSummary) => ({
    accountId: m.accountId,
    folder: m.folder,
    uid: m.uid,
    uidValidity: m.uidValidity,
  });
  const LISA = 'lisa@example.com';
  let id = '';
  const put = async (
    folder: string,
    l: { from: string; subject: string; headers?: string; text?: string }[],
    flag: string[] = [],
  ) => {
    const c = imapClient(LISA);
    await c.connect();
    for (const m of l)
      await c.append(
        folder,
        rawMessage({ to: LISA, date: new Date(), id: crypto.randomUUID(), ...m }),
        flag,
        new Date(),
      );
    await c.logout();
  };
  const arrival = async (subject: string) =>
    (await listAll(`accountId=${id}&folder=INBOX`)).find((m) => m.subject === subject);
  const perform = (m: MessageSummary, action: MessageAction) =>
    api<ActionResult>('POST', '/api/messages/actions', { messages: [ref(m)], action });
  const learned = async () => (await api<{ spam: number; ham: number }>('GET', '/api/spam')).json;

  beforeAll(async () => {
    const c = imapClient(LISA);
    await c.connect();
    for (const f of ['Spam', 'Trash', 'Archive']) await c.mailboxCreate(f).catch(() => undefined);
    await c.logout();
    id = (await api<AccountView>('POST', '/api/accounts', accountInput(LISA, 'Lisa', '#8b5cf6'))).json.id;
    await api('DELETE', '/api/spam');
  });
  afterAll(async () => {
    await api('DELETE', '/api/spam');
    await api('DELETE', `/api/accounts/${id}`);
  });

  it("avvisa di un mittente falso, nell'elenco e nel messaggio, finché non si dice che va bene", async () => {
    const forged = 'Authentication-Results: mx.example.net; dmarc=fail header.from=banca.example.com\r\n';
    await put('INBOX', [
      { from: 'Banca <info@banca.example.com>', subject: 'falso', headers: forged },
      { from: 'Zia <zia@altrove.example>', subject: 'vera' },
    ]);
    const m = (await arrival('falso'))!;
    expect(m.spam?.[0]).toContain('banca.example.com');
    expect((await arrival('vera'))!.spam).toBeUndefined();
    const opened = async () =>
      (
        await api<MessageDetail>(
          'GET',
          `/api/message?accountId=${id}&folder=INBOX&uid=${m.uid}&uidValidity=${m.uidValidity}`,
        )
      ).json;
    expect((await opened()).spam).toEqual(m.spam);
    expect((await api('POST', '/api/not-spam', { messages: [ref(m)] })).status).toBe(200);
    expect((await arrival('falso'))!.spam).toBeUndefined();
    expect((await opened()).spam).toBeUndefined();
  });

  it('impara da ciò che entra ed esce da Spam', async () => {
    const from = 'Offerte <promo@negozio.example>';
    await put('INBOX', [
      { from: from, subject: 'uno' },
      { from: from, subject: 'due' },
    ]);
    expect((await arrival('due'))!.spam).toBeUndefined();
    const before = await learned();
    await perform((await arrival('uno'))!, { type: 'move', destination: 'Spam' });
    expect(await until(async () => !!(await arrival('due'))!.spam)).toBe(true);
    expect((await learned()).spam).toBe(before.spam + 1);
    const [inSpam] = await listAll(`accountId=${id}&folder=Spam`);
    expect(inSpam!.spam).toBeUndefined();
    await perform(inSpam!, { type: 'move', destination: 'INBOX' });
    expect(await until(async () => !(await arrival('due'))!.spam)).toBe(true);
    expect(await learned()).toEqual({ spam: before.spam, ham: before.ham + 1 });
  });

  it("impara dalla posta che c'è già e riconosce le parole", async () => {
    const n = [...Array(12).keys()];
    await put(
      'Spam',
      n.map((i) => ({
        from: `Casino <v${i}@premi${i}.example>`,
        subject: 'Hai vinto un bonus esclusivo',
        text: 'Ritira subito il tuo premio gratis al casino online',
      })),
    );
    await put(
      'INBOX',
      n.map((i) => ({
        from: `Marta <m${i}@ditta${i}.example>`,
        subject: 'Riunione di progetto',
        text: 'Ti mando il verbale e le date della prossima settimana',
      })),
      ['\\Seen'],
    );
    await put('INBOX', [
      {
        from: 'Bonus <x@nuovo.example>',
        subject: 'Il tuo bonus esclusivo',
        text: 'Premio gratis: ritira subito al casino',
      },
      { from: 'Luca <l@studio.example>', subject: 'Verbale della riunione', text: 'Le date della prossima settimana' },
    ]);
    expect((await arrival('Il tuo bonus esclusivo'))!.spam).toBeUndefined();
    const r = (await api<{ spam: number; ham: number; errors: unknown[] }>('POST', '/api/spam/learn')).json;
    expect(r.spam).toBeGreaterThanOrEqual(12);
    expect(r.ham).toBeGreaterThanOrEqual(12);
    expect(r.errors).toEqual([]);
    expect((await arrival('Il tuo bonus esclusivo'))!.spam).toHaveLength(1);
    expect((await arrival('Verbale della riunione'))!.spam).toBeUndefined();
    // A second time doesn't count double.
    expect((await api('POST', '/api/spam/learn')).json).toMatchObject({ spam: r.spam });
  });

  it('si spegne', async () => {
    const { preferences } = (await api<{ preferences: Record<string, unknown> }>('GET', '/api/me')).json;
    expect(preferences.spamFilter).toBe(true);
    await api('PUT', '/api/preferences', { ...preferences, spamFilter: false });
    expect((await arrival('Il tuo bonus esclusivo'))!.spam).toBeUndefined();
    await api('PUT', '/api/preferences', preferences);
  });
});

describe('sender-domain image allowlist', () => {
  const html = '<p>Sale!</p><img src="https://img.example.com/banner.png">';
  const refs: Record<string, string> = {};
  const message = async (name: string, remote?: '0' | '1') =>
    (await api<MessageDetail>('GET', `/api/message?${refs[name]}${remote ? `&remote=${remote}` : ''}`)).json;
  const asMallory = async () => {
    const malloryCookie = await ctx.enter('mallory');
    return async (method: 'GET' | 'POST' | 'DELETE', url: string, body?: unknown) => {
      const res = await ctx.inject({
        method,
        url,
        headers: { cookie: malloryCookie, 'x-posta': '1', ...(body ? { 'content-type': 'application/json' } : {}) },
        payload: body ? JSON.stringify(body) : undefined,
      });
      return { status: res.statusCode, json: JSON.parse(res.body) as unknown };
    };
  };

  beforeAll(async () => {
    // A separate folder, so the INBOX counts used above are unaffected.
    const a = imapClient(ALICE);
    await a.connect();
    await a.mailboxCreate('Newsletters').catch(() => undefined);
    const date = new Date(Date.UTC(2026, 1, 1, 12));
    const seed: [string, string, string?][] = [
      ['plain', 'Shop <news@news.example.com>'],
      [
        'spoofed',
        'Shop <news@news.example.com>',
        'Authentication-Results: mx.example.net; spf=fail; dmarc=fail (p=reject) header.from=news.example.com\r\n' +
          'Authentication-Results: mx.example.net; dmarc=pass header.from=news.example.com\r\n',
      ],
      [
        'passed',
        'Shop <news@news.example.com>',
        'Authentication-Results: mx.example.net; dkim=pass; dmarc=pass header.from=news.example.com\r\n',
      ],
      ['lookalike', 'Shop <news@badexample.com>'],
    ];
    for (const [name, from, headers] of seed) {
      await a.append(
        'Newsletters',
        rawMessage({ from, to: ALICE, subject: `allowlist ${name}`, date, id: `allow-${name}`, html, headers }),
        [],
        date,
      );
    }
    await a.logout();
    const list = await listAll(`accountId=${accounts.alice!.id}&folder=Newsletters`);
    for (const m of list)
      refs[m.subject.replace('allowlist ', '')] =
        `accountId=${m.accountId}&folder=Newsletters&uid=${m.uid}&uidValidity=${m.uidValidity}`;
    expect(Object.keys(refs).sort()).toEqual(['lookalike', 'passed', 'plain', 'spoofed']);
  });

  it('blocks images by default and reports the sender domain', async () => {
    const d = await message('plain');
    expect(d.remoteContentLoaded).toBe(false);
    expect(d.remoteContentBlocked).toBe(1);
    expect(d.senderDomain).toEqual({ domain: 'news.example.com', display: 'news.example.com' });
    expect(d.imagesAllowedBy).toBeNull();
    expect(d.html).not.toContain('data:image/png');
  });

  it('shows images from everyone when asked to, except in spam, in the trash and from forged senders', async () => {
    const a = imapClient(ALICE);
    await a.connect();
    const elsewhere: string[] = [];
    for (const f of ['Spam', 'Spam/Vecchi', 'Trash']) {
      await a.mailboxCreate(f.split('/')).catch(() => undefined);
      await a.append(
        f.replace('/', a.namespace ? a.namespace.delimiter : '/'),
        rawMessage({
          from: 'Shop <news@news.example.com>',
          to: ALICE,
          subject: `immagini ${f}`,
          date: new Date(),
          id: `sempre-${f.replace('/', '-')}`,
          html,
        }),
        [],
        new Date(),
      );
    }
    await a.logout();
    const folders = (await api<AccountFolders[]>('GET', '/api/folders')).json
      .find((f) => f.accountId === accounts.alice!.id)!
      .folders.map((f) => f.path);
    for (const f of folders.filter((p) => /^(Spam|Trash)/.test(p))) {
      const m = (await listAll(`accountId=${accounts.alice!.id}&folder=${encodeURIComponent(f)}`)).find((x) =>
        x.subject.startsWith('immagini '),
      )!;
      elsewhere.push(
        `accountId=${m.accountId}&folder=${encodeURIComponent(f)}&uid=${m.uid}&uidValidity=${m.uidValidity}`,
      );
    }
    expect(elsewhere).toHaveLength(3);
    const { preferences } = (await api<{ preferences: Record<string, unknown> }>('GET', '/api/me')).json;
    expect(preferences.alwaysShowImages).toBe(false);
    await api('PUT', '/api/preferences', { ...preferences, alwaysShowImages: true });
    try {
      for (const name of ['plain', 'passed', 'lookalike'])
        expect(await message(name), name).toMatchObject({
          remoteContentLoaded: true,
          remoteContentBlocked: 0,
          imagesAllowedBy: null,
        });
      expect(await message('spoofed')).toMatchObject({
        remoteContentLoaded: false,
        remoteContentBlocked: 1,
        allowlistSkipped: 'dmarc-fail',
      });
      expect((await message('plain', '0')).remoteContentLoaded).toBe(false);
      for (const q of elsewhere) {
        expect((await api<MessageDetail>('GET', `/api/message?${q}`)).json, q).toMatchObject({
          remoteContentLoaded: false,
          remoteContentBlocked: 1,
        });
        expect((await api<MessageDetail>('GET', `/api/message?${q}&remote=1`)).json.remoteContentLoaded, q).toBe(true);
      }
      // Without exceptions; an app that doesn't know the choice leaves it as it is.
      await api('PUT', '/api/preferences', { ...preferences, alwaysShowImages: true, imagesEverywhere: true });
      const { imagesEverywhere: _, ...older } = preferences;
      expect(
        (await api<{ imagesEverywhere: boolean }>('PUT', '/api/preferences', { ...older, alwaysShowImages: true })).json
          .imagesEverywhere,
      ).toBe(true);
      expect(await message('spoofed')).toMatchObject({
        remoteContentLoaded: true,
        remoteContentBlocked: 0,
        allowlistSkipped: null,
      });
      for (const q of elsewhere)
        expect((await api<MessageDetail>('GET', `/api/message?${q}`)).json, q).toMatchObject({
          remoteContentLoaded: true,
          remoteContentBlocked: 0,
        });
      // On its own it does nothing.
      await api('PUT', '/api/preferences', { ...preferences, imagesEverywhere: true });
      expect((await message('spoofed')).remoteContentLoaded).toBe(false);
    } finally {
      await api('PUT', '/api/preferences', preferences);
    }
  });

  it('validates domains and requires the CSRF header', async () => {
    expect((await api('GET', '/api/image-domains')).json).toEqual([]);
    for (const domain of ['com', 'not a domain', '127.0.0.1', 'a..example.com', '']) {
      expect((await api('POST', '/api/image-domains', { domain })).status, domain).toBe(400);
    }
    expect((await api('POST', '/api/image-domains', { nope: 1 })).status).toBe(400);
    const noCsrf = await ctx.inject({
      method: 'POST',
      url: '/api/image-domains',
      headers: { cookie, 'content-type': 'application/json' },
      payload: '{"domain":"example.com"}',
    });
    expect(noCsrf.statusCode).toBe(403);
    expect((await ctx.inject({ method: 'GET', url: '/api/image-domains' })).statusCode).toBe(401);
    expect((await api('GET', '/api/image-domains')).json).toEqual([]);
  });

  it('inlines images automatically for an allowlisted domain and its subdomains', async () => {
    const added = await api('POST', '/api/image-domains', { domain: 'Example.COM' });
    expect(added.status).toBe(200);
    expect(added.json).toEqual([{ domain: 'example.com', display: 'example.com' }]);
    // Adding again is harmless; IDN input is stored as punycode.
    await api('POST', '/api/image-domains', { domain: 'example.com.' });
    expect((await api('POST', '/api/image-domains', { domain: 'Bücher.example' })).json).toEqual([
      { domain: 'example.com', display: 'example.com' },
      { domain: 'xn--bcher-kva.example', display: 'bücher.example' },
    ]);

    for (const name of ['plain', 'passed']) {
      const d = await message(name);
      expect(d.remoteContentLoaded, name).toBe(true);
      expect(d.remoteContentBlocked).toBe(0);
      expect(d.imagesAllowedBy).toEqual({ domain: 'example.com', display: 'example.com' });
      expect(d.html).toContain(`data:image/png;base64,${PIXEL.toString('base64')}`);
      expect(d.html).not.toContain('img.example.com');
    }
    // remote=0 (used for quoting in replies) asks nobody for anything, but keeps the pictures already seen.
    const quoted = await message('plain', '0');
    expect(quoted.remoteContentLoaded).toBe(false);
    expect(quoted.html).toContain(`data:image/png;base64,${PIXEL.toString('base64')}`);
    expect(quoted.html).not.toContain('img.example.com');
  });

  it('does not auto-load lookalike domains or messages that failed DMARC', async () => {
    const lookalike = await message('lookalike');
    expect(lookalike.remoteContentLoaded).toBe(false);
    expect(lookalike.imagesAllowedBy).toBeNull();

    const spoofed = await message('spoofed');
    expect(spoofed.remoteContentLoaded).toBe(false);
    expect(spoofed.allowlistSkipped).toBe('dmarc-fail');
    expect(spoofed.html).not.toContain('data:image/png');
    // The user can still load them by hand.
    const loaded = await message('spoofed', '1');
    expect(loaded.remoteContentLoaded).toBe(true);
    expect(loaded.html).toContain('data:image/png');
  });

  it("keeps every user's list separate", async () => {
    const as = await asMallory();
    expect((await as('GET', '/api/image-domains')).json).toEqual([]);
    expect((await as('POST', '/api/image-domains', { domain: 'other.test' })).json).toEqual([
      { domain: 'other.test', display: 'other.test' },
    ]);
    // Mallory can't remove (or even see) another user's entries.
    expect((await as('DELETE', '/api/image-domains/example.com')).status).toBe(404);
    expect((await api<{ domain: string }[]>('GET', '/api/image-domains')).json.map((d) => d.domain)).toEqual([
      'example.com',
      'xn--bcher-kva.example',
    ]);
    expect((await as('GET', '/api/image-domains')).json).toEqual([{ domain: 'other.test', display: 'other.test' }]);
  });

  it('stops auto-loading once the domain is removed', async () => {
    expect((await api('DELETE', '/api/image-domains/not_a_domain')).status).toBe(400);
    expect((await api('DELETE', `/api/image-domains/${encodeURIComponent('BÜCHER.example')}`)).status).toBe(200);
    expect((await api('DELETE', '/api/image-domains/example.com')).json).toEqual([]);
    expect((await api('DELETE', '/api/image-domains/example.com')).status).toBe(404);
    const d = await message('plain');
    expect(d.remoteContentLoaded).toBe(false);
    expect(d.imagesAllowedBy).toBeNull();
  });
});

describe('large messages', () => {
  // Over LIGHT_LOAD_MIN_BYTES: an HTML body with an inline image, plus a big attachment.
  const photo = crypto.randomBytes(300 * 1024);
  const archive = crypto.randomBytes(3 * 1024 * 1024);
  const b64 = (b: Buffer) => b.toString('base64').replace(/.{76}/g, '$&\r\n');
  let q = '';
  let ref = { accountId: '', folder: 'Large', uid: 0, uidValidity: '' };

  beforeAll(async () => {
    const a = imapClient(ALICE);
    await a.connect();
    await a.mailboxCreate('Large').catch(() => undefined);
    const raw = Buffer.from(
      `From: ${BOB}\r\nTo: ${ALICE}\r\nSubject: Holiday photos\r\nDate: ${new Date(Date.UTC(2026, 5, 1)).toUTCString()}\r\n` +
        'Message-ID: <large1@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary="outer"\r\n\r\n' +
        '--outer\r\nContent-Type: multipart/related; boundary="rel"\r\n\r\n' +
        '--rel\r\nContent-Type: multipart/alternative; boundary="alt"\r\n\r\n' +
        '--alt\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nLook at this photo, Ålesund!\r\n' +
        '--alt\r\nContent-Type: text/html; charset=iso-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n' +
        '<p>Look at this photo, =C5lesund!</p><img src=3D"cid:photo1@example.com" width=3D"400">\r\n' +
        '--alt--\r\n' +
        '--rel\r\nContent-Type: image/jpeg; name="photo.jpg"\r\nContent-Transfer-Encoding: base64\r\nContent-ID: <photo1@example.com>\r\nContent-Disposition: inline; filename="photo.jpg"\r\n\r\n' +
        `${b64(photo)}\r\n--rel--\r\n` +
        '--outer\r\nContent-Type: application/zip; name="all.zip"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename="all.zip"\r\n\r\n' +
        `${b64(archive)}\r\n--outer--\r\n`,
    );
    await a.append('Large', raw, [], new Date());
    await a.logout();
    const [msg] = await listAll(`accountId=${accounts.alice!.id}&folder=Large`);
    ref = { accountId: msg!.accountId, folder: 'Large', uid: msg!.uid, uidValidity: msg!.uidValidity };
    q = `accountId=${ref.accountId}&folder=Large&uid=${ref.uid}&uidValidity=${ref.uidValidity}`;
  });

  it('opens a large message without its attachments: text and HTML at once, images as placeholders', async () => {
    const res = await api<MessageDetail>('GET', `/api/message?${q}`);
    expect(res.status).toBe(200);
    const d = res.json;
    expect(d.partial).toBe(true);
    expect(d.subject).toBe('Holiday photos');
    expect(d.from[0]!.address).toBe(BOB);
    expect(d.text).toContain('Look at this photo, Ålesund!');
    // The HTML part was in ISO-8859-1 and quoted-printable: decoded to the same text.
    expect(d.html).toContain('Look at this photo, Ålesund!');
    expect(d.html).toMatch(/<img[^>]*data-posta-part="1\.2"/);
    expect(d.html).not.toContain('data:image');
    // The response carries no attachment bytes.
    expect(JSON.stringify(d).length).toBeLessThan(20_000);
    const byName = Object.fromEntries(d.attachments.map((a) => [a.filename, a]));
    expect(byName['photo.jpg']).toMatchObject({
      part: '1.2',
      mimeType: 'image/jpeg',
      inline: true,
      contentId: 'photo1@example.com',
    });
    expect(byName['all.zip']).toMatchObject({ part: '2', mimeType: 'application/zip', inline: false });
    // Sizes are estimates from the encoded size, within a few percent.
    expect(Math.abs(byName['all.zip']!.size - archive.length) / archive.length).toBeLessThan(0.03);
  });

  it('downloads a single attachment or inline image of a large message by its part', async () => {
    const photoRes = await ctx.inject({ method: 'GET', url: `/api/attachment?${q}&part=1.2`, headers: { cookie } });
    expect(photoRes.statusCode).toBe(200);
    expect(photoRes.rawPayload.equals(photo)).toBe(true);
    const zip = await ctx.inject({ method: 'GET', url: `/api/attachment?${q}&part=2`, headers: { cookie } });
    expect(zip.statusCode).toBe(200);
    expect(zip.headers['content-disposition']).toContain('all.zip');
    expect(zip.rawPayload.equals(archive)).toBe(true);
  });

  it('rejects malformed or missing attachment parts', async () => {
    expect(
      (await ctx.inject({ method: 'GET', url: `/api/attachment?${q}&part=1;x`, headers: { cookie } })).statusCode,
    ).toBe(400);
    expect(
      (await ctx.inject({ method: 'GET', url: `/api/attachment?${q}&part=1&index=0`, headers: { cookie } })).statusCode,
    ).toBe(400);
    expect((await ctx.inject({ method: 'GET', url: `/api/attachment?${q}`, headers: { cookie } })).statusCode).toBe(
      400,
    );
    expect(
      (await ctx.inject({ method: 'GET', url: `/api/attachment?${q}&part=9`, headers: { cookie } })).statusCode,
    ).toBe(404);
  });

  it('forwards attachments of a large message by part', async () => {
    const res = await multipart<SendResult>(
      '/api/send',
      compose(accounts.alice!.id, {
        to: BOB,
        subject: 'Fwd: Holiday photos',
        html: '<p>See attached</p>',
        forwardFrom: { ...ref, indices: [], parts: ['2'] },
      }),
    );
    expect(res.status).toBe(200);
    const sent = await listAll(`accountId=${accounts.alice!.id}&folder=Sent&q=Holiday`);
    expect(sent[0]!.subject).toBe('Fwd: Holiday photos');
    expect(sent[0]!.hasAttachments).toBe(true);
  });
});

describe('disiscrizione', () => {
  const ONE_CLICK = 'List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n';
  const put = async (id: string, headers: string) => {
    const c = imapClient(ALICE);
    await c.connect();
    await c.append(
      'INBOX',
      rawMessage({
        from: 'News <news@negozio.example>',
        to: ALICE,
        subject: `Disdetta ${id}`,
        date: new Date(),
        id: `disdetta-${id}`,
        headers,
      }),
    );
    await c.logout();
    const [m] = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=${encodeURIComponent(`Disdetta ${id}`)}`);
    const ref = { accountId: m!.accountId, folder: m!.folder, uid: m!.uid, uidValidity: m!.uidValidity };
    const d = (await api<MessageDetail>('GET', `/api/message?${new URLSearchParams({ ...ref, uid: String(ref.uid) })}`))
      .json;
    return { ref, how: d.unsubscribe };
  };
  it("con un clic: la chiede il server, solo all'indirizzo scritto nel messaggio e senza cookie", async () => {
    const { ref, how } = await put(
      'clic',
      `List-Unsubscribe: <mailto:via@negozio.example>, <https://negozio.example/via?id=1>\r\n${ONE_CLICK}`,
    );
    expect(how).toEqual({ kind: 'clic', host: 'negozio.example' });
    expect(ctx.unsubscriptions).toEqual([]);
    expect((await api('POST', '/api/message/unsubscribe', { ...ref, url: 'https://altro.example/' })).json).toEqual({
      ok: true,
      host: 'negozio.example',
    });
    expect(ctx.unsubscriptions).toEqual([
      { url: 'https://negozio.example/via?id=1', body: 'List-Unsubscribe=One-Click', cookie: undefined },
    ]);
    // From now on the open mail says it, here and in the others of the same sender.
    const reread = async (x: typeof ref) =>
      (await api<MessageDetail>('GET', `/api/message?${new URLSearchParams({ ...x, uid: String(x.uid) })}`)).json;
    expect(Date.now() - Date.parse((await reread(ref)).unsubscribedAt!)).toBeLessThan(60_000);
    const anotherList = await put('altra', `List-Unsubscribe: <https://negozio.example/via?id=2>\r\n${ONE_CLICK}`);
    expect((await reread(anotherList.ref)).unsubscribedAt).toBeDefined();
  });
  it('se il servizio rifiuta lo si dice', async () => {
    const { ref } = await put('rifiutata', `List-Unsubscribe: <https://negozio.example/rotta>\r\n${ONE_CLICK}`);
    const r = await api<{ error: string }>('POST', '/api/message/unsubscribe', ref);
    expect(r.status).toBe(502);
    expect(r.json.error).toContain('500');
  });
  it('per messaggio o sul sito: il server non fa niente', async () => {
    const before = ctx.unsubscriptions.length;
    const cases = [
      [
        'mail',
        'List-Unsubscribe: <mailto:via@negozio.example?subject=via>\r\n',
        { kind: 'mail', mailto: 'mailto:via@negozio.example?subject=via' },
      ],
      [
        'sito',
        'List-Unsubscribe: <https://negozio.example/via>\r\n',
        { kind: 'pagina', url: 'https://negozio.example/via', host: 'negozio.example' },
      ],
      ['interno', `List-Unsubscribe: <https://192.168.1.1/via>\r\n${ONE_CLICK}`, undefined],
    ] as const;
    for (const [id, h, expected] of cases) {
      const { ref, how } = await put(id, h);
      expect(how, id).toEqual(expected);
      expect((await api('POST', '/api/message/unsubscribe', ref)).status, id).toBe(400);
    }
    expect(ctx.unsubscriptions).toHaveLength(before);
  });
  it('senza intestazione si prende il link scritto in fondo, che dice anche che è una newsletter', async () => {
    const html =
      '<p>Novità</p><p>Puoi annullare l’iscrizione alla newsletter <a href="http://negozio.example/fondo">qui</a>.</p>';
    const read = async (id: string, from: string, body: string, subject = `Fondo ${id}`) => {
      const c = imapClient(ALICE);
      await c.connect();
      await c.append(
        'INBOX',
        [
          `From: ${from}`,
          `To: ${ALICE}`,
          `Subject: ${subject}`,
          `Date: ${new Date().toUTCString()}`,
          `Message-ID: <fondo-${id}@negozio.example>`,
          'MIME-Version: 1.0',
          'Content-Type: text/html; charset=utf-8',
          '',
          body,
        ].join('\r\n'),
      );
      await c.logout();
      const [m] = await listAll(`accountId=${accounts.alice!.id}&folder=INBOX&q=${encodeURIComponent(`Fondo ${id}`)}`);
      const q = { accountId: m!.accountId, folder: m!.folder, uid: String(m!.uid), uidValidity: m!.uidValidity };
      const d = (await api<MessageDetail>('GET', `/api/message?${new URLSearchParams(q)}`)).json;
      return { category: d.category, how: d.unsubscribe };
    };
    expect(await read('link', 'noreply@news.negozio.example', html)).toEqual({
      category: 'newsletter',
      how: { kind: 'pagina', url: 'http://negozio.example/fondo', host: 'negozio.example' },
    });
    expect(await read('niente', 'noreply@news.negozio.example', '<p>Novità</p>')).toEqual({
      category: 'newsletter',
      how: undefined,
    });
    // The headers say nothing: the way out written in the text does.
    const found = { kind: 'pagina', url: 'http://negozio.example/fondo', host: 'negozio.example' };
    expect(await read('muto', 'noreply@negozio.example', html)).toEqual({ category: 'newsletter', how: found });
    expect(await read('bottega', 'ciao@negozio.example', html)).toEqual({ category: 'newsletter', how: found });
    // Not in an answer, which may quote one, nor from who sends notices or writes about an account.
    expect(await read('risposta', 'anna@negozio.example', html, 'Re: Fondo risposta')).toEqual({
      category: 'person',
      how: undefined,
    });
    expect(await read('avviso', 'alerts@negozio.example', html)).toEqual({ category: 'notification', how: undefined });
    expect(await read('conto', 'noreply@negozio.example', html, 'Fondo conto: la tua fattura')).toEqual({
      category: 'notification',
      how: undefined,
    });
    expect(await read('senza', 'noreply@negozio.example', '<p>Novità</p>')).toEqual({
      category: 'notification',
      how: undefined,
    });
  });
  it('con un mittente forse falso lo dice, e chiede solo a chi lo sa', async () => {
    const before = ctx.unsubscriptions.length;
    const { ref, how } = await put(
      'falso',
      `Authentication-Results: mx.example.com; dmarc=fail header.from=negozio.example\r\nList-Unsubscribe: <https://negozio.example/falso>\r\n${ONE_CLICK}`,
    );
    expect(how).toEqual({ kind: 'clic', host: 'negozio.example' });
    const q = new URLSearchParams({
      accountId: ref.accountId,
      folder: ref.folder,
      uid: String(ref.uid),
      uidValidity: ref.uidValidity,
    });
    expect((await api<{ unsubscribeForged?: boolean }>('GET', `/api/message?${q}`)).json.unsubscribeForged).toBe(true);
    expect((await api('POST', '/api/message/unsubscribe', ref)).status).toBe(400);
    expect(ctx.unsubscriptions).toHaveLength(before);
    expect((await api('POST', '/api/message/unsubscribe', { ...ref, forged: true })).json).toEqual({
      ok: true,
      host: 'negozio.example',
    });
    expect(ctx.unsubscriptions.slice(before).map((d) => d.url)).toEqual(['https://negozio.example/falso']);
  });
});

describe('segna tutto come letto', () => {
  it('segna solo ciò che era da leggere, si annulla, e vale per una cartella o per tutte le caselle', async () => {
    const id = accounts.alice!.id;
    const unread = async () =>
      (await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=INBOX&unread=1&limit=200`)).json.messages
        .map((m) => m.uid)
        .sort();
    const all = (await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=INBOX&limit=200`)).json.messages;
    const refs = all.map(({ accountId, folder, uid, uidValidity }) => ({ accountId, folder, uid, uidValidity }));
    await api('POST', '/api/messages/actions', { messages: refs, action: { type: 'seen', value: true } });
    await api('POST', '/api/messages/actions', { messages: refs.slice(0, 1), action: { type: 'seen', value: false } });
    const before = await unread();
    expect(before).toHaveLength(1);
    const r = await api<ReadAllResult>('POST', '/api/folders/read', { accountId: id, folder: 'INBOX' });
    expect(r.json).toEqual({
      marked: [{ accountId: id, folder: 'INBOX', uidValidity: refs[0]!.uidValidity, uids: before }],
      errors: [],
    });
    expect(await unread()).toEqual([]);
    const m = r.json.marked[0]!;
    await api('POST', '/api/messages/actions', {
      messages: m.uids.map((uid) => ({ accountId: id, folder: 'INBOX', uidValidity: m.uidValidity, uid })),
      action: { type: 'seen', value: false },
    });
    expect(await unread()).toEqual(before);
    await api('POST', '/api/folders/read', { accountId: null, folder: 'INBOX' });
    const f = (await api<AccountFolders[]>('GET', '/api/folders')).json;
    expect(f.map((a) => a.folders.find((x) => x.specialUse === 'inbox')!.unread)).toEqual(f.map(() => 0));
    expect((await api('POST', '/api/folders/read', { accountId: 'di-un-altro', folder: 'INBOX' })).status).toBe(404);
    expect(
      (await api('POST', '/api/folders/read', { accountId: id, folder: 'Non esiste' })).status,
    ).toBeGreaterThanOrEqual(400);
  });
});
