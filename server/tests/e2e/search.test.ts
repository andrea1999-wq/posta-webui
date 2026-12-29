import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, ListResponse } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** Filters typed in the search, against a real IMAP server, and the latest searches kept for every device. */
const gm = inject('greenmail')[Number(process.env.VITEST_POOL_ID) - 1]!;
const IO = 'cerca@example.com';
let ctx: Motore;
let cookie = '';
let altro = '';
let id = '';

async function api<T>(method: string, url: string, body?: unknown, chi = cookie): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({ method, url, headers: { cookie: chi, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
const cerca = async (q: string) => {
  const r = await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=INBOX&q=${encodeURIComponent(q)}`);
  expect([r.status, r.json.errors], q).toEqual([200, []]);
  return r.json.messages.map((m) => m.subject).sort();
};

beforeAll(async () => {
  ctx = new Motore();
  await ctx.avvia();
  cookie = await ctx.entra('ricerche');
  altro = await ctx.entra('altro');
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: IO, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  const m = (da: string, oggetto: string, corpo: string) => `From: ${da}\r\nTo: ${IO}\r\nSubject: ${oggetto}\r\nMessage-ID: <${oggetto.replace(/ /g, '')}@example.com>\r\n\r\n${corpo}\r\n`;
  await c.append('INBOX', m('Anna <anna@example.com>', 'Fattura luce', 'Ecco la bolletta'), [], new Date('2024-03-10T12:00:00Z'));
  await c.append('INBOX', m('Anna <anna@example.com>', 'Cena', 'Porto la fattura'), ['\\Seen'], new Date('2024-05-10T12:00:00Z'));
  await c.append('INBOX', m('Bruno <bruno@example.com>', 'Fattura gas', 'Da parte di anna@example.com'), ['\\Seen', '\\Flagged'], new Date('2024-07-10T12:00:00Z'));
  await c.logout();
  const s = { host: gm.host, tls: 'none', user: IO, password: 'x' };
  const r = await api<AccountView>('POST', '/api/accounts', { name: 'Cerca', displayName: 'Anna', email: IO, color: '#4965d6', appendSent: true, imap: { ...s, port: gm.imapPort }, smtp: { ...s, port: gm.smtpPort } });
  expect(r.status).toBe(200);
  id = r.json.id;
});
afterAll(() => ctx?.close());

describe('ricerca', () => {
  it('capisce i filtri, da soli e insieme alle parole', async () => {
    expect(await cerca('fattura')).toEqual(['Cena', 'Fattura gas', 'Fattura luce']);
    expect(await cerca('da:anna@example.com')).toEqual(['Cena', 'Fattura luce']);
    expect(await cerca('from: anna@example.com fattura')).toEqual(['Cena', 'Fattura luce']);
    expect(await cerca('oggetto:fattura')).toEqual(['Fattura gas', 'Fattura luce']);
    expect(await cerca('von:anna@example.com betreff:"fattura luce"')).toEqual(['Fattura luce']);
    expect(await cerca('è:nonletto')).toEqual(['Fattura luce']);
    expect(await cerca('is:starred')).toEqual(['Fattura gas']);
    expect(await cerca('dopo:1/4/2024 prima:2024-07-01')).toEqual(['Cena']);
    expect(await cerca('da:nessuno@example.com')).toEqual([]);
  });
  it('un filtro non può aggiungere comandi per il server di posta', async () => {
    // GreenMail refuses parentheses even inside quotes: an error is fine, more messages than asked are not.
    for (const q of ['da:"x) UNSEEN ("', 'da:"x\\"', 'oggetto:"x\r\nA1 LOGOUT"', 'da:x\u0000']) {
      const r = await api<ListResponse>('GET', `/api/messages?accountId=${id}&folder=INBOX&q=${encodeURIComponent(q)}`);
      expect([r.status, r.json.messages], q).toEqual([200, []]);
    }
    expect(await cerca('fattura')).toHaveLength(3);
  });
  it('ricorda le ultime ricerche, ognuno le sue', async () => {
    expect((await api('GET', '/api/searches')).json).toEqual([]);
    for (const q of ['treno', 'da:anna@example.com', 'Treno']) expect((await api('POST', '/api/searches', { q })).status).toBe(200);
    expect((await api('GET', '/api/searches')).json).toEqual(['Treno', 'da:anna@example.com']);
    expect((await api('GET', '/api/searches', undefined, altro)).json).toEqual([]);
    expect((await api('POST', '/api/searches/remove', { q: 'Treno' })).json).toEqual(['da:anna@example.com']);
    expect((await api('POST', '/api/searches/remove', {})).json).toEqual([]);
    expect((await ctx.inject({ method: 'GET', url: '/api/searches' })).statusCode).toBe(401);
  });
});
