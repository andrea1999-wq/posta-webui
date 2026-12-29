import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { inflateRawSync } from 'node:zlib';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, Transfer } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** Export and import of whole mailboxes, against a real IMAP server. */
const gm = inject('greenmail');
const DA = 'esporta@example.com';
const A = 'importa@example.com';
let ctx: Motore;
let cookie = '';
let altro = '';
const id: Record<string, string> = {};
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'posta-prova-trasferimenti-'));

const client = (user: string) => {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user, pass: 'x' }, logger: false });
  c.on('error', () => {});
  return c;
};
const crudo = (n: string, corpo = 'Ciao') => `From: Marco <marco@example.com>\r\nTo: ${DA}\r\nSubject: Messaggio ${n}\r\nDate: Tue, 02 Jan 2024 10:20:30 +0000\r\nMessage-ID: <${n}@example.com>\r\n\r\n${corpo}\r\n`;
async function api<T>(method: string, url: string, body?: unknown, chi = cookie): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({ method, url, headers: { cookie: chi, 'x-posta': '1', ...(body !== undefined && !Buffer.isBuffer(body) ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : Buffer.isBuffer(body) ? body : JSON.stringify(body) });
  return { status: r.statusCode, json: r.body ? (JSON.parse(r.body) as T) : (undefined as T) };
}
async function contenuto(user: string) {
  const c = client(user);
  await c.connect();
  const o: Record<string, { testo: string; flag: string[]; data: number }[]> = {};
  for (const f of await c.list()) {
    const l = await c.getMailboxLock(f.path);
    o[f.path] = [];
    if ((c.mailbox as { exists: number }).exists) for await (const m of c.fetch('1:*', { source: true, flags: true, internalDate: true })) o[f.path]!.push({ testo: m.source!.toString('latin1'), flag: [...m.flags!].filter((x) => x !== '\\Recent').sort(), data: new Date(m.internalDate!).getTime() });
    o[f.path]!.sort((a, b) => a.testo.localeCompare(b.testo));
    l.release();
  }
  await c.logout();
  return o;
}
/** Up to 40 s: GreenMail sends its answers in pieces and waits about 40 ms between them, twice for each message stored. */
async function finito(chi = cookie, kind = 'import'): Promise<Transfer> {
  for (let i = 0; i < 800; i++) {
    const t = (await api<Transfer[]>('GET', '/api/transfers', undefined, chi)).json.find((x) => x.kind === kind);
    if (t && t.state !== 'running') return t;
    await new Promise((r) => setTimeout(r, 50));
  }
  throw new Error('non finisce');
}
async function importa(name: string, dati: Buffer, accountId: string, folder?: string, taglio = 1000) {
  const c = await api<{ id: string }>('POST', '/api/import', { name, size: dati.length });
  expect(c.status).toBe(200);
  let at = 0;
  while (at < dati.length) at = (await api<{ received: number }>('PUT', `/api/import/${c.json.id}?at=${at}`, dati.subarray(at, at + taglio))).json.received;
  expect((await api('POST', `/api/import/${c.json.id}`, { accountId, folder })).status).toBe(200);
  return finito();
}

/** Reads a WinZip AES-256 archive from the published format alone, without the library that wrote it. */
function apriAes(z: Buffer, password: string): Record<string, Buffer> {
  const fine = z.lastIndexOf(Buffer.from('PK\x05\x06', 'latin1'));
  const o: Record<string, Buffer> = {};
  for (let i = 0, p = z.readUInt32LE(fine + 16); i < z.readUInt16LE(fine + 10); i++) {
    const [lungo, nome, extra, nota, da] = [z.readUInt32LE(p + 20), z.readUInt16LE(p + 28), z.readUInt16LE(p + 30), z.readUInt16LE(p + 32), z.readUInt32LE(p + 42)];
    expect([z.readUInt16LE(p + 8) & 1, z.readUInt16LE(p + 10)]).toEqual([1, 99]);
    const x = z.subarray(p + 46 + nome, p + 46 + nome + extra);
    let e = 0;
    while (x.readUInt16LE(e) !== 0x9901) e += 4 + x.readUInt16LE(e + 2);
    expect(x[e + 8]).toBe(3); // AES-256
    const inizio = da + 30 + z.readUInt16LE(da + 26) + z.readUInt16LE(da + 28);
    const dati = z.subarray(inizio, inizio + lungo);
    const k = crypto.pbkdf2Sync(password, dati.subarray(0, 16), 1000, 66, 'sha1');
    if (!k.subarray(64).equals(dati.subarray(16, 18))) throw new Error('password');
    const cifrati = dati.subarray(18, -10);
    if (!crypto.createHmac('sha1', k.subarray(32, 64)).update(cifrati).digest().subarray(0, 10).equals(dati.subarray(-10))) throw new Error('rovinato');
    // Its counter is little-endian: the keystream is made block by block.
    const blocchi = Buffer.alloc(Math.ceil(cifrati.length / 16) * 16);
    for (let b = 0; b * 16 < blocchi.length; b++) blocchi.writeUInt32LE(b + 1, b * 16);
    const flusso = crypto.createCipheriv('aes-256-ecb', k.subarray(0, 32), null).setAutoPadding(false).update(blocchi);
    const chiaro = Buffer.from(cifrati.map((c, n) => c ^ flusso[n]!));
    o[z.subarray(p + 46, p + 46 + nome).toString()] = x.readUInt16LE(e + 9) === 8 ? inflateRawSync(chiaro) : chiaro;
    p += 46 + nome + extra + nota;
  }
  return o;
}

beforeAll(async () => {
  ctx = new Motore({});
  await ctx.avvia();
  cookie = await ctx.entra('trasferimenti');
  altro = await ctx.entra('altro');
  const c = client(DA);
  await c.connect();
  for (const f of ['Sent', 'Lavoro', 'Lavoro.Clienti', 'Vuota']) await c.mailboxCreate(f);
  const quando = new Date('2023-05-06T07:08:09Z');
  await c.append('INBOX', crudo('1', 'Riga\r\nFrom qui\r\n>From citato\r\n\r\nFrom Marco Tue 10:20 2024'), ['\\Seen', '\\Flagged'], quando);
  await c.append('INBOX', crudo('2'), [], quando);
  await c.append('Sent', crudo('3'), ['\\Seen', '\\Answered'], quando);
  await c.append('Lavoro', crudo('4', 'x'.repeat(200_000)), ['\\Seen'], quando);
  for (let i = 0; i < 120; i++) await c.append('Lavoro.Clienti', crudo(`c${i}`), i % 2 ? ['\\Seen'] : [], quando);
  await c.logout();
  for (const email of [DA, A]) {
    const s = { host: gm.host, tls: 'none', user: email, password: 'x' };
    const r = await api<AccountView>('POST', '/api/accounts', { name: email.split('@')[0], displayName: 'Anna', email, color: '#4965d6', appendSent: true, imap: { ...s, port: gm.imapPort }, smtp: { ...s, port: gm.smtpPort } });
    expect(r.status).toBe(200);
    id[email] = r.json.id;
  }
});
afterAll(async () => {
  await ctx?.close();
  fs.rmSync(tmp, { recursive: true, force: true });
});

describe('esporta e importa', () => {
  let zip: Buffer;
  it('esporta tutte le cartelle in uno ZIP che gli altri programmi leggono', async () => {
    const r = await ctx.inject({ method: 'GET', url: `/api/export?id=e1&accountId=${id[DA]}`, headers: { cookie } });
    expect(r.statusCode).toBe(200);
    expect(r.headers['content-disposition']).toMatch(/^attachment; filename="Posta-esporta@example\.com-\d{4}-\d\d-\d\d\.zip"$/);
    zip = r.rawPayload;
    expect(await finito(cookie, 'export')).toMatchObject({ id: 'e1', state: 'done', done: 124, failed: 0, percent: 100 });
    const f = path.join(tmp, 'a.zip');
    fs.writeFileSync(f, zip);
    // Python's own reader: neither ours nor the library that wrote it.
    const l = JSON.parse(execFileSync('python3', ['-I', '-c', `
import zipfile, mailbox, json, sys, os
z = zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; z.extractall(sys.argv[2])
print(json.dumps({n: [[m['Message-ID'], m.get_flags()] for m in mailbox.mbox(os.path.join(sys.argv[2], n))] for n in z.namelist()}))`, f, tmp]).toString()) as Record<string, [string, string][]>;
    expect(Object.keys(l).sort()).toEqual(['Inbox.mbox', 'Lavoro.mbox', 'Lavoro/Clienti.mbox', 'Sent.mbox', 'Vuota.mbox']);
    expect(l['Inbox.mbox']).toEqual([['<1@example.com>', 'ROF'], ['<2@example.com>', 'O']]);
    expect(l['Sent.mbox']).toEqual([['<3@example.com>', 'ROA']]);
    expect(l['Lavoro/Clienti.mbox']).toHaveLength(120);
  });
  it('rimette tutto in un’altra casella, identico, e la seconda volta non ripete niente', async () => {
    expect(await importa('posta.zip', zip, id[A]!)).toMatchObject({ state: 'done', done: 124, skipped: 0, failed: 0 });
    const [prima, dopo] = [await contenuto(DA), await contenuto(A)];
    delete prima.Vuota;
    expect(dopo).toEqual(prima);
    expect(await importa('posta.zip', zip, id[A]!)).toMatchObject({ state: 'done', done: 0, skipped: 124 });
    expect(await contenuto(A)).toEqual(prima);
    expect(fs.readdirSync(path.join(ctx.dati, 'importa'))).toEqual([]);
  });
  it('importa un MBOX o un EML nella cartella scelta, o in una nuova', async () => {
    const mbox = Buffer.from(`From - Tue Jan 02 10:20:30 2024\nX-Mozilla-Status: 0000\n${crudo('m1').replaceAll('\r\n', '\n')}\nFrom - Tue Jan 02 10:20:31 2024\n${crudo('m2').replaceAll('\r\n', '\n')}`);
    expect(await importa('Vecchia posta.mbox', mbox, id[A]!, 'Lavoro', 77)).toMatchObject({ state: 'done', done: 2 });
    expect(await importa('Vecchia posta.mbox', mbox, id[A]!)).toMatchObject({ state: 'done', done: 2 });
    expect(await importa('uno.eml', Buffer.from(crudo('u1')), id[A]!)).toMatchObject({ state: 'done', done: 1 });
    const c = await contenuto(A);
    expect(c.Lavoro).toHaveLength(3);
    expect(c['Vecchia posta']!.map((x) => [x.testo, x.flag])).toEqual([[crudo('m1'), []], [crudo('m2'), ['\\Seen']]]);
    expect(c.Importati).toMatchObject([{ testo: crudo('u1'), data: Date.UTC(2024, 0, 2, 10, 20, 30) }]);
  });
  it('la posta vecchia importata resta sotto quella di oggi, pagina per pagina', async () => {
    const box = 'Mescolata';
    const c = client(A);
    await c.connect();
    await c.mailboxCreate(box);
    const nuova = (n: string, giorno: number, flag: string[] = ['\\Seen']) => c.append(box, crudo(n), flag, new Date(Date.UTC(2026, 5, giorno)));
    for (let i = 1; i <= 4; i++) await nuova(`oggi${i}`, i);
    const elenco = async (q = '') => {
      const visti: string[] = [];
      let cursor: string | null = '';
      for (let n = 0; cursor !== null && n < 20; n++) {
        const r: { messages: { messageId?: string; uid: number }[]; cursor: string | null } = (await api<{ messages: { uid: number }[]; cursor: string | null }>('GET', `/api/messages?accountId=${id[A]}&folder=${box}&limit=3&cursor=${cursor}${q}`)).json;
        visti.push(...r.messages.map((m) => String(m.uid)));
        cursor = r.cursor;
      }
      return visti;
    };
    expect(await elenco()).toEqual(['4', '3', '2', '1']);
    // The first page stays valid across the import: its bookmark has no date.
    const prima = (await api<{ cursor: string }>('GET', `/api/messages?accountId=${id[A]}&folder=${box}&limit=3`)).json.cursor;
    const mbox = Buffer.from([5, 2, 4, 1, 3].map((g) => `From - Tue Jan 0${g} 10:20:30 2024\r\nStatus: ${g === 4 ? 'O' : 'RO'}\r\n${crudo(`vecchia${g}`)}\r\n`).join(''));
    expect(await importa('v.mbox', mbox, id[A]!, box)).toMatchObject({ state: 'done', done: 5 });
    const giusto = ['4', '3', '2', '1', '5', '7', '9', '6', '8'];
    expect(await elenco()).toEqual(giusto);
    const dopo = (await api<{ messages: { uid: number }[] }>('GET', `/api/messages?accountId=${id[A]}&folder=${box}&limit=3&cursor=${prima}`)).json;
    expect(dopo.messages.map((m) => m.uid)).toEqual([1, 5, 7]);
    expect(await elenco('&unread=1')).toEqual(['7']);
    // New mail on top, deleted mail gone, and it is remembered after a restart.
    await nuova('oggi5', 5);
    await c.mailboxOpen(box);
    await c.messageDelete('3,9', { uid: true });
    await c.logout();
    expect(await elenco()).toEqual(['10', '4', '2', '1', '5', '7', '6', '8']);
    await ctx.ferma();
    await ctx.avvia();
    expect(await elenco()).toEqual(['10', '4', '2', '1', '5', '7', '6', '8']);
  });
  it('esporta con una password, che serve per rileggerlo', async () => {
    const password = 'una frase lunga è meglio';
    const chiudi = (id: string, password: string) => api('POST', '/api/export', { id, password });
    const scarica = (n: string) => ctx.inject({ method: 'GET', url: `/api/export?id=${n}&accountId=${id[DA]}&locked=1`, headers: { cookie } });
    expect((await chiudi('c1', 'corta')).status).toBe(400);
    // Without the password nothing goes out: never an open file in place of a protected one.
    expect((await scarica('c1')).statusCode).toBe(400);
    expect(await finito(cookie, 'export')).toMatchObject({ state: 'failed', error: expect.stringContaining('password') });
    expect((await chiudi('c2', password)).status).toBe(200);
    const r = await scarica('c2');
    expect(r.statusCode).toBe(200);
    const z = r.rawPayload;
    expect(await finito(cookie, 'export')).toMatchObject({ id: 'c2', state: 'done', done: 124 });
    // Used once.
    expect((await scarica('c2')).statusCode).toBe(400);
    expect(Object.keys(apriAes(z, password)).sort()).toEqual(['Inbox.mbox', 'Lavoro.mbox', 'Lavoro/Clienti.mbox', 'Sent.mbox', 'Vuota.mbox']);
    expect(apriAes(z, password)['Inbox.mbox']!.toString()).toContain('Message-ID: <1@example.com>');
    expect(() => apriAes(z, 'un’altra password')).toThrow('password');

    const c = (await api<{ id: string }>('POST', '/api/import', { name: 'c.zip', size: z.length })).json.id;
    await api('PUT', `/api/import/${c}?at=0`, z);
    const prova = (password?: string) => api<{ error: string }>('POST', `/api/import/${c}`, { accountId: id[A], password });
    expect(await prova()).toMatchObject({ status: 423, json: { error: 'Questo file è protetto da una password' } });
    expect(await prova('un’altra password')).toMatchObject({ status: 423, json: { error: 'La password del file non è giusta' } });
    expect((await prova(password)).status).toBe(200);
    expect(await finito()).toMatchObject({ state: 'done', done: 0, skipped: 124, failed: 0 });
    // One byte changed inside: noticed.
    const guasto = Buffer.from(z);
    guasto[z.length >> 2]! ^= 0xff;
    const g = (await api<{ id: string }>('POST', '/api/import', { name: 'g.zip', size: z.length })).json.id;
    await api('PUT', `/api/import/${g}?at=0`, guasto);
    expect((await api('POST', `/api/import/${g}`, { accountId: id[A], password })).status).toBe(200);
    expect(await finito()).toMatchObject({ state: 'failed', error: 'Il file è rovinato' });
    expect(fs.readdirSync(path.join(ctx.dati, 'importa'))).toEqual([]);
    // Neither the password nor its trace in the log.
    expect(ctx.diario).not.toContain('una frase lunga');
  });
  it('spiega i file che non vanno bene', async () => {
    expect(await importa('foto.png', Buffer.from('\x89PNG\r\n\r\nniente'), id[A]!)).toMatchObject({ state: 'failed', done: 0, failed: 1 });
    for (const n of [zip.length >> 1, zip.length - 100, zip.length - 1]) expect(await importa('a.zip', zip.subarray(0, n), id[A]!)).toMatchObject({ state: 'failed', error: 'Il file è rovinato' });
    const guasto = Buffer.from(zip);
    guasto[zip.length >> 2]! ^= 0xff;
    expect(await importa('a.zip', guasto, id[A]!)).toMatchObject({ state: 'failed', error: 'Il file è rovinato' });
    expect(await importa('a.tgz', Buffer.from('\x1f\x8b\x08ciao', 'latin1'), id[A]!)).toMatchObject({ state: 'failed', error: expect.stringContaining('ZIP') });
    expect(await importa('a.mbox', Buffer.from(crudo('n1')), id[A]!, 'Non esiste')).toMatchObject({ state: 'failed', error: 'Cartella non trovata' });
    expect((await api('POST', '/api/import', { name: 'x', size: 0 })).status).toBe(400);
    expect((await api('POST', '/api/import', { name: 'x', size: 1e15 })).status).toBe(413);
  });
  it('non mostra e non tocca le cose degli altri', async () => {
    expect((await api('GET', `/api/export?id=x&accountId=${id[DA]}`, undefined, altro)).status).toBe(404);
    expect((await api<unknown[]>('GET', '/api/transfers', undefined, altro)).json).toEqual([]);
    const c = (await api<{ id: string }>('POST', '/api/import', { name: 'a.mbox', size: 10 })).json.id;
    expect((await api('PUT', `/api/import/${c}?at=0`, Buffer.from('ciao'), altro)).status).toBe(404);
    expect((await api('PUT', `/api/import/${c}?at=0`, Buffer.from('ciao ciao ciao'))).status).toBe(400);
    // Half uploaded: it doesn't start, and says how far it got to whoever sends the wrong piece.
    expect((await api<{ received: number }>('PUT', `/api/import/${c}?at=0`, Buffer.from('ciao'))).json.received).toBe(4);
    expect((await api<{ received: number }>('PUT', `/api/import/${c}?at=0`, Buffer.from('ciao'))).json.received).toBe(4);
    expect((await api('POST', `/api/import/${c}`, { accountId: id[A] })).status).toBe(404);
    expect((await api('DELETE', `/api/import/${c}`)).status).toBe(200);
    expect(fs.readdirSync(path.join(ctx.dati, 'importa'))).toEqual([]);
    expect((await ctx.inject({ method: 'GET', url: '/api/transfers' })).statusCode).toBe(401);
  });
  it('si può fermare, e chi smette di scaricare non lascia niente in corso', async () => {
    const tanti = Buffer.from(Array.from({ length: 3000 }, (_, i) => `From - Tue Jan 02 10:20:30 2024\r\n${crudo(`t${i}`)}\r\n`).join(''));
    const c = (await api<{ id: string }>('POST', '/api/import', { name: 'Tanti.mbox', size: tanti.length })).json.id;
    await api('PUT', `/api/import/${c}?at=0`, tanti);
    await api('POST', `/api/import/${c}`, { accountId: id[A] });
    await api('DELETE', `/api/transfers/${c}`);
    const t = await finito();
    expect(t.state).toBe('cancelled');
    expect(t.done).toBeLessThan(3000);
    const stop = new AbortController();
    const r = await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/export?id=e2&accountId=${id[DA]}`, { headers: { cookie }, signal: stop.signal });
    await r.body!.getReader().read();
    stop.abort();
    expect(['cancelled', 'done']).toContain((await finito(cookie, 'export')).state);
  });
});
