import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, ListResponse } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Filters typed in the search, against a real IMAP server, and the latest searches kept for every device. */
const gm = inject('greenmail');
const IO = 'cerca@example.com';
let ctx: Engine;
let cookie = '';
let other = '';
let id = '';

async function api<T>(method: string, url: string, body?: unknown, who = cookie): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie: who, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
const search = async (q: string) => {
  const r = await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=INBOX&q=${encodeURIComponent(q)}`);
  expect([r.status, r.json.errors], q).toEqual([200, []]);
  return r.json.messages.map((m) => m.subject).sort();
};

beforeAll(async () => {
  ctx = new Engine();
  await ctx.startUp();
  cookie = await ctx.enter('ricerche');
  other = await ctx.enter('altro');
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: IO, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  await c.connect();
  const m = (from: string, subject: string, body: string) =>
    `From: ${from}\r\nTo: ${IO}\r\nSubject: ${subject}\r\nMessage-ID: <${subject.replace(/ /g, '')}@example.com>\r\n\r\n${body}\r\n`;
  await c.append(
    'INBOX',
    m('Anna <anna@example.com>', 'Fattura luce', 'Ecco la bolletta'),
    [],
    new Date('2024-03-10T12:00:00Z'),
  );
  await c.append(
    'INBOX',
    m('Anna <anna@example.com>', 'Cena', 'Porto la fattura'),
    ['\\Seen'],
    new Date('2024-05-10T12:00:00Z'),
  );
  await c.append(
    'INBOX',
    m('Bruno <bruno@example.com>', 'Fattura gas', 'Da parte di anna@example.com'),
    ['\\Seen', '\\Flagged'],
    new Date('2024-07-10T12:00:00Z'),
  );
  await c.logout();
  const s = { host: gm.host, tls: 'none', user: IO, password: 'x' };
  const r = await api<AccountView>('POST', '/api/accounts', {
    name: 'Cerca',
    displayName: 'Anna',
    email: IO,
    color: '#4965d6',
    appendSent: true,
    imap: { ...s, port: gm.imapPort },
    smtp: { ...s, port: gm.smtpPort },
  });
  expect(r.status).toBe(200);
  id = r.json.id;
});
afterAll(() => ctx?.close());

describe('ricerca', () => {
  it('capisce i filtri, da soli e insieme alle parole', async () => {
    expect(await search('fattura')).toEqual(['Cena', 'Fattura gas', 'Fattura luce']);
    expect(await search('da:anna@example.com')).toEqual(['Cena', 'Fattura luce']);
    expect(await search('from: anna@example.com fattura')).toEqual(['Cena', 'Fattura luce']);
    expect(await search('oggetto:fattura')).toEqual(['Fattura gas', 'Fattura luce']);
    expect(await search('von:anna@example.com betreff:"fattura luce"')).toEqual(['Fattura luce']);
    expect(await search('è:nonletto')).toEqual(['Fattura luce']);
    expect(await search('is:starred')).toEqual(['Fattura gas']);
    expect(await search('dopo:1/4/2024 prima:2024-07-01')).toEqual(['Cena']);
    expect(await search('da:nessuno@example.com')).toEqual([]);
  });
  it('un filtro non può aggiungere comandi per il server di posta', async () => {
    // GreenMail refuses parentheses even inside quotes: an error is fine, more messages than asked are not.
    for (const q of ['da:"x) UNSEEN ("', 'da:"x\\"', 'oggetto:"x\r\nA1 LOGOUT"', 'da:x\u0000']) {
      const r = await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=INBOX&q=${encodeURIComponent(q)}`);
      expect([r.status, r.json.messages], q).toEqual([200, []]);
    }
    expect(await search('fattura')).toHaveLength(3);
  });
  it('ricorda le ultime ricerche, ognuno le sue', async () => {
    expect((await api('GET', '/api/searches')).json).toEqual([]);
    for (const q of ['treno', 'da:anna@example.com', 'Treno'])
      expect((await api('POST', '/api/searches', { q })).status).toBe(200);
    expect((await api('GET', '/api/searches')).json).toEqual(['Treno', 'da:anna@example.com']);
    expect((await api('GET', '/api/searches', undefined, other)).json).toEqual([]);
    expect((await api('POST', '/api/searches/remove', { q: 'Treno' })).json).toEqual(['da:anna@example.com']);
    expect((await api('POST', '/api/searches/remove', {})).json).toEqual([]);
    expect((await ctx.inject({ method: 'GET', url: '/api/searches' })).statusCode).toBe(401);
  });
});
