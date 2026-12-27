import fs from 'node:fs';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { ListResponse } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** The mail kept on disk: it fills by itself, survives a restart, follows what happens to the mailbox and goes away with it. */
const gm = inject('greenmail');
const ctx = new Motore({ POSTA_PROVA_ARCHIVIO: '1', POSTA_ARCHIVIO_MB: '2048' });
const H = { 'x-posta': '1', 'content-type': 'application/json' };
const email = 'archivio@example.com';
let cookie = '';
let id = '';
const server = (port: number) => ({ host: gm.host, port, tls: 'none' as const, user: email, password: 'pw' });
const chiedi = (method: string, url: string, payload?: unknown) => ctx.inject({ method, url, headers: { ...H, cookie }, payload: payload === undefined ? undefined : JSON.stringify(payload) });
async function conImap(fn: (c: ImapFlow) => Promise<unknown>) {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: email, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  try { await fn(c); } finally { await c.logout(); }
}
const mail = (oggetto: string, testo: string) => Buffer.from(`From: Ida <ida@example.com>\r\nTo: ${email}\r\nSubject: ${oggetto}\r\nMessage-ID: <${oggetto.replace(/\W/g, '')}@example.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n${testo}\r\n`);
const conta = (dove: string) => {
  const db = new DatabaseSync(path.join(ctx.dati, 'mail.db'), { readOnly: true });
  try { return (db.prepare(`SELECT COUNT(*) AS n FROM messages WHERE ${dove}`).get() as { n: number }).n; } finally { db.close(); }
};
const finche = async (f: () => boolean) => { for (const t = Date.now(); !f(); ) { if (Date.now() - t > 15_000) throw new Error('attesa finita'); await new Promise((r) => setTimeout(r, 100)); } };
const cerca = async (q: string, svelta = true) => JSON.parse((await chiedi('GET', `/api/messages?accountId=${id}&folder=INBOX&q=${encodeURIComponent(q)}${svelta ? '&quick=1' : ''}`)).body) as ListResponse;

beforeAll(async () => {
  await ctx.avvia();
  cookie = await ctx.entra();
  await conImap(async (c) => {
    await c.append('INBOX', mail('Preventivo', 'La caldaia nuova costa pochissimo'), []);
    await c.append('INBOX', mail('Cena', 'Prenotato il ristorante'), ['\\Seen']);
  });
  const r = await chiedi('POST', '/api/accounts', { name: 'a', displayName: 'a', email, color: '#123456', imap: server(gm.imapPort), smtp: server(gm.smtpPort), appendSent: false });
  expect(r.statusCode, r.body).toBe(200);
  id = (JSON.parse(r.body) as { id: string }).id;
  // The first round starts one second after the server does: this way it finds the mailbox.
  await ctx.ferma('SIGTERM');
  await ctx.avvia();
  await finche(() => conta('body IS NOT NULL AND summary IS NOT NULL') === 2);
}, 60_000);
afterAll(() => ctx.close());

describe('mail tenute su disco', () => {
  it('si riempie da solo e nel file non si legge niente', () => {
    for (const f of fs.readdirSync(ctx.dati).filter((x) => x.startsWith('mail.db'))) {
      const b = fs.readFileSync(path.join(ctx.dati, f));
      for (const s of ['caldaia', 'Preventivo', 'ida@example.com']) expect(b.includes(s), `${f} ${s}`).toBe(false);
    }
  });
  it('dopo un riavvio la ricerca risponde subito, con le parole del testo, poi arriva quella vera', async () => {
    await ctx.ferma();
    await ctx.avvia();
    const p = await cerca('caldaia');
    expect(p).toMatchObject({ stale: true, cursor: null });
    expect(p.messages.map((m) => [m.subject, m.seen])).toEqual([['Preventivo', false]]);
    expect((await cerca('ristorante')).messages.map((m) => [m.subject, m.seen])).toEqual([['Cena', true]]);
    const vera = await cerca('caldaia', false);
    expect(vera.stale).toBeFalsy();
    expect(vera.messages.map((m) => m.subject)).toEqual(['Preventivo']);
    // Nothing on disk: no empty page first, straight to the mail server.
    expect((await cerca('introvabile')).stale).toBeFalsy();
  });
  it('un messaggio dal disco si apre intero, e se sulla casella non c\'è più non si apre', async () => {
    const m = (await cerca('Cena')).messages[0]!;
    const url = `/api/message?${new URLSearchParams({ accountId: id, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`;
    const r = await chiedi('GET', url);
    expect(r.statusCode, r.body).toBe(200);
    expect((JSON.parse(r.body) as { text: string }).text).toContain('Prenotato il ristorante');
    await conImap(async (c) => { const l = await c.getMailboxLock('INBOX'); try { await c.messageDelete(String(m.uid), { uid: true }); } finally { l.release(); } });
    await ctx.ferma();
    await ctx.avvia();
    expect((await chiedi('GET', url)).statusCode).toBe(404);
    // The next round takes it off the disk too.
    await finche(() => conta('1') === 1);
  });
  it('una casella tolta porta via le sue mail', async () => {
    expect((await chiedi('DELETE', `/api/accounts/${id}`)).statusCode).toBe(200);
    expect(conta('1')).toBe(0);
  });
});
