import net, { type AddressInfo } from 'node:net';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, expect, inject, it } from 'vitest';
import type { ListResponse } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/**
 * The lists kept ready are read a few mailboxes at a time. In front of GreenMail there's a relay that holds every reading
 * of a list for a moment, and counts how many are going on together.
 */
const TOGETHER = 2;
const NAMES = ['uno', 'due', 'tre', 'quattro', 'cinque', 'sei'].map((n) => `turno-${n}`);
const gm = inject('greenmail');
const ctx = new Engine({ POSTA_BACKGROUND_MAILBOXES: String(TOGETHER) });
const H = { 'x-posta': '1', 'content-type': 'application/json' };
const count = { now: 0, most: 0, all: 0 };
let passing: net.Server;
let cookie = '';

beforeAll(async () => {
  passing = net.createServer((c) => {
    const d = net.connect(gm.imapPort, gm.host);
    d.on('data', (b) => c.write(b));
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      if (!/UID FLAGS INTERNALDATE\)/.test(b.toString('latin1'))) return void d.write(b);
      count.all++;
      count.most = Math.max(count.most, ++count.now);
      setTimeout(() => {
        count.now--;
        if (d.writable) d.write(b);
      }, 300);
    });
  });
  await new Promise<void>((ok) => passing.listen(0, '127.0.0.1', ok));
  await ctx.startUp();
  cookie = await ctx.enter();
});
afterAll(async () => {
  await ctx.close();
  passing?.close();
});

it('gli elenchi che nessuno aspetta leggono poche caselle alla volta, e non ne saltano nessuna', async () => {
  const port = (passing.address() as AddressInfo).port;
  for (const name of NAMES) {
    const email = `${name}@example.com`;
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: email, pass: 'x' },
      logger: false,
    });
    await c.connect();
    await c.append('INBOX', Buffer.from(`From: a@example.com\r\nTo: ${email}\r\nSubject: ${name}\r\n\r\nciao\r\n`), []);
    await c.logout();
    const server = (p: number) => ({ host: gm.host, port: p, tls: 'none', user: email, password: 'pw' });
    const r = await ctx.inject({
      method: 'POST',
      url: '/api/accounts',
      headers: { ...H, cookie },
      payload: JSON.stringify({
        name,
        displayName: name,
        email,
        color: '#123456',
        imap: server(port),
        smtp: server(gm.smtpPort),
        appendSent: false,
      }),
    });
    expect(r.statusCode, r.body).toBe(200);
  }
  Object.assign(count, { most: 0, all: 0 });
  // With a page open the server keeps the lists ready by itself: nothing is asked from here.
  const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
  for (const t = Date.now(); count.all < NAMES.length;) {
    if (Date.now() - t > 30_000) throw new Error(`attesa finita: ${JSON.stringify(count)}`);
    await new Promise((r) => setTimeout(r, 50));
  }
  // One more is the other lists, which go one at a time next to this one.
  expect(count.most).toBeGreaterThan(0);
  expect(count.most).toBeLessThanOrEqual(TOGETHER + 1);
  ws.close();
  const r = await ctx.inject({ method: 'GET', url: '/api/messages?folder=INBOX', headers: { ...H, cookie } });
  expect(r.statusCode, r.body).toBe(200);
  const list = JSON.parse(r.body) as ListResponse;
  expect(list.errors).toEqual([]);
  expect(list.messages.map((m) => m.subject).sort()).toEqual([...NAMES].sort());
}, 60_000);
