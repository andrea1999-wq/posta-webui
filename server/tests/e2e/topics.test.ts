import { ImapFlow } from 'imapflow';
import fs from 'node:fs';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { ListResponse } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Categories: what arrives is put in the right one, the user can change everything and is remembered, also after a restart. */
const gm = inject('greenmail');
const ctx = new Engine({ POSTA_PROVA_CATEGORIE: '1' });
const H = { 'x-posta': '1', 'content-type': 'application/json' };
const email = 'categorie@example.com';
let cookie = '';
let id = '';
interface Topics {
  on: boolean;
  available: boolean;
  topics: { id: string; name: string; builtin: boolean; rules: unknown[]; total: number; unread: number }[];
  removed: number;
  error?: string;
}
const server = (port: number) => ({ host: gm.host, port, tls: 'none' as const, user: email, password: 'pw' });
const ask = (method: string, url: string, payload?: unknown) =>
  ctx.inject({
    method,
    url,
    headers: { ...H, cookie, 'accept-language': 'it' },
    payload: payload === undefined ? undefined : JSON.stringify(payload),
  });
const topics = async (method = 'GET', url = '', payload?: unknown) =>
  JSON.parse((await ask(method, `/api/topics${url}`, payload)).body) as Topics;
const list = async (t: string, other = '') =>
  JSON.parse(
    (await ask('GET', `/api/messages?folder=${encodeURIComponent(`\\Topic:${t}`)}${other}`)).body,
  ) as ListResponse;
const howMany = (t: Topics, k: string) => t.topics.find((x) => x.id === k)?.total;
const mail = (n: number, from: string, subject: string, text: string) =>
  Buffer.from(
    `From: ${from}\r\nTo: ${email}\r\nSubject: ${subject}\r\nMessage-ID: <cat${n}@example.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n${text}\r\n`,
  );

beforeAll(async () => {
  await ctx.startUp();
  cookie = await ctx.enter();
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: email, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  await c.connect();
  await c.append('INBOX', mail(1, 'Luce <info@luce.example>', 'La tua bolletta di marzo', 'Importo da pagare'), []);
  await c.append('INBOX', mail(2, 'Luce <info@luce.example>', 'La tua bolletta di aprile', 'Importo da pagare'), []);
  await c.append('INBOX', mail(3, 'Paghe <hr@ditta.example>', 'Busta paga di aprile', 'In allegato'), []);
  await c.append(
    'INBOX',
    mail(4, 'Marta <marta@example.org>', 'Cena di sabato', 'Alle otto da me &zwnj; &zwnj; &zwnj;'),
    [],
  );
  await c.logout();
  const r = await ask('POST', '/api/accounts', {
    name: 'a',
    displayName: 'a',
    email,
    color: '#123456',
    imap: server(gm.imapPort),
    smtp: server(gm.smtpPort),
    appendSent: false,
  });
  expect(r.statusCode, r.body).toBe(200);
  id = (JSON.parse(r.body) as { id: string }).id;
  await ctx.stop('SIGTERM');
  // Left by an older version.
  fs.writeFileSync(path.join(ctx.data, 'mail.db'), 'x');
  await ctx.startUp();
  for (const t = Date.now(); howMany(await topics(), 'bills') !== 2;) {
    if (Date.now() - t > 20_000) throw new Error('attesa finita');
    await new Promise((r) => setTimeout(r, 200));
  }
}, 60_000);
afterAll(() => ctx.close());

describe('categorie', () => {
  it('quelle di serie si riempiono da sole, con il nome nella lingua di chi legge', async () => {
    const t = await topics();
    expect(t).toMatchObject({ on: true, available: true, removed: 0 });
    expect(t.topics.find((x) => x.id === 'bills')).toMatchObject({
      name: 'Bollette e fatture',
      builtin: true,
      total: 2,
      unread: 2,
    });
    expect(howMany(t, 'payslip')).toBe(1);
    const english = JSON.parse(
      (await ctx.inject({ method: 'GET', url: '/api/topics', headers: { ...H, cookie, 'accept-language': 'en' } }))
        .body,
    ) as Topics;
    expect(english.topics.find((x) => x.id === 'payslip')!.name).toBe('Payslips');
  });
  it('l’elenco di una categoria è fatto come gli altri: pagine, ricerca, solo da leggere', async () => {
    const single = await list('bills', '&limit=1');
    expect(single.messages).toHaveLength(1);
    expect(single.messages[0]).toMatchObject({ accountId: id, folder: 'INBOX', topic: 'bills' });
    const two = await list('bills', `&limit=1&cursor=${encodeURIComponent(single.cursor!)}`);
    expect(two.cursor).toBeNull();
    expect([single, two].map((p) => p.messages[0]!.subject).sort()).toEqual([
      'La tua bolletta di aprile',
      'La tua bolletta di marzo',
    ]);
    expect((await list('bills', '&q=marzo')).messages.map((m) => m.subject)).toEqual(['La tua bolletta di marzo']);
    expect((await list('bills', '&unread=1')).messages).toHaveLength(2);
    expect((await list('bills', `&q=${encodeURIComponent(`casella:${email}`)}`)).messages).toHaveLength(2);
    expect((await list('bills', `&q=${encodeURIComponent(`marzo casella:${email}`)}`)).messages).toHaveLength(1);
    expect((await list('bills', '&q=casella:altra')).messages).toEqual([]);
    expect((await list('nessuna')).messages).toEqual([]);
    expect((await ask('GET', `/api/messages?folder=${encodeURIComponent('\\Topic:bills')}&cursor=x`)).statusCode).toBe(
      400,
    );
  });
  it('sul server resta solo dove sono le mail, non che cosa dicono', () => {
    expect(fs.existsSync(path.join(ctx.data, 'mail.db'))).toBe(false);
    for (const f of fs.readdirSync(ctx.data)) {
      const b = fs.readFileSync(path.join(ctx.data, f));
      for (const s of ['bolletta', 'Busta paga', 'luce.example', 'Importo'])
        expect(b.includes(s), `${f} ${s}`).toBe(false);
    }
  });
  it('i riempitivi invisibili non si vedono nell’anteprima', async () => {
    const l = JSON.parse((await ask('GET', `/api/messages?accountId=${id}&folder=INBOX`)).body) as ListResponse;
    const m = l.messages.find((x) => x.subject === 'Cena di sabato')!;
    expect(m.snippet).toBe('Alle otto da me');
    expect(m.topic).toBeUndefined();
  });
  it('una categoria a mano con la sua regola, poi cambiata ed eliminata', async () => {
    const t = await topics('POST', '', {
      name: 'Amici',
      rules: [{ all: true, conditions: [{ in: 'from', words: 'marta@' }] }],
    });
    const my = t.topics.at(-1)!;
    expect(my).toMatchObject({ name: 'Amici', builtin: false, total: 1 });
    expect((await topics('PUT', `/${my.id}`, { name: 'Famiglia', rules: [] })).topics.at(-1)).toMatchObject({
      name: 'Famiglia',
      rules: [],
      total: 0,
    });
    expect((await topics('DELETE', `/${my.id}`)).topics.some((x) => x.id === my.id)).toBe(false);
    expect((await ask('POST', '/api/topics', { name: ' ' })).statusCode).toBe(400);
    expect((await ask('PUT', '/api/topics/nessuna', { name: 'X' })).statusCode).toBe(400);
  });
  it('se l’utente corregge, vale anche dopo un riavvio', async () => {
    const m = (await list('payslip')).messages[0]!;
    const reference = { accountId: m.accountId, folder: m.folder, uid: m.uid, uidValidity: m.uidValidity };
    const t = await topics('POST', '/said', { messages: [reference], topic: 'paperwork', sender: true });
    expect([howMany(t, 'payslip'), howMany(t, 'paperwork')]).toEqual([0, 1]);
    await ctx.stop();
    await ctx.startUp();
    expect(howMany(await topics(), 'paperwork')).toBe(1);
    expect(howMany(await topics('POST', '/said', { messages: [reference], topic: null }), 'paperwork')).toBe(0);
    expect((await ask('POST', '/api/topics/said', { messages: [reference], topic: 'nessuna' })).statusCode).toBe(400);
  });
  it('"segna tutto come letto" in una categoria tocca solo quella', async () => {
    const r = await ask('POST', '/api/folders/read', { accountId: null, folder: '\\Topic:bills' });
    expect(r.statusCode, r.body).toBe(200);
    expect((JSON.parse(r.body) as { marked: { uids: number[] }[] }).marked[0]!.uids).toHaveLength(2);
    expect((await topics()).topics.find((x) => x.id === 'bills')).toMatchObject({ total: 2, unread: 0 });
    const l = JSON.parse((await ask('GET', `/api/messages?accountId=${id}&folder=INBOX`)).body) as ListResponse;
    expect(l.messages.filter((m) => !m.seen)).toHaveLength(2);
  });
  it('quelle di serie si eliminano e si rimettono; tutto si può spegnere', async () => {
    const result = await topics('DELETE', '/bills');
    expect([result.removed, howMany(result, 'bills')]).toEqual([1, undefined]);
    expect(howMany(await topics('POST', '/defaults'), 'bills')).toBe(2);
    expect(await topics('PUT', '/settings', { on: false })).toMatchObject({ on: false, available: true });
    expect((await list('bills')).messages).toEqual([]);
    expect(howMany(await topics('PUT', '/settings', { on: true }), 'bills')).toBe(2);
  });
  it('una categoria si nasconde dal menu senza eliminarla', async () => {
    const result = await topics('PUT', '/bills/menu', { on: false });
    expect(result.topics.find((x) => x.id === 'bills')).toMatchObject({ hidden: true, total: 2 });
    expect((await list('bills')).messages).toHaveLength(2);
    expect((await topics('PUT', '/bills/menu', { on: true })).topics.find((x) => x.id === 'bills')).toMatchObject({
      hidden: false,
    });
    expect((await ask('PUT', '/api/topics/nessuna/menu', { on: false })).statusCode).toBe(400);
  });
  it('una mail cancellata altrove sparisce dalla sua categoria aprendola', async () => {
    const m = (await list('bills')).messages[0]!;
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: email, pass: 'x' },
      logger: false,
    });
    c.on('error', () => {});
    await c.connect();
    const l = await c.getMailboxLock('INBOX');
    try {
      await c.messageDelete(String(m.uid), { uid: true });
    } finally {
      l.release();
      await c.logout();
    }
    expect((await list('bills')).messages.map((x) => x.uid)).not.toContain(m.uid);
    expect(howMany(await topics(), 'bills')).toBe(1);
  });
  it('un altro utente non vede né tocca niente', async () => {
    expect((await ctx.inject({ method: 'GET', url: '/api/topics', headers: H })).statusCode).toBe(401);
  });
});
