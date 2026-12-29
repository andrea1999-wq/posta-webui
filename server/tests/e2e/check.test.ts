import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { ListResponse, MessageCheck } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** The message check, with a fake clamd speaking the real protocol (chunked INSTREAM). */
const gm = inject('greenmail');
const EVA = 'eva.controllo@example.com';
const via = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'clamd-')), 's');
let ctx: Motore;
let cookie = '';
let clamd: net.Server;
let visti: Buffer[] = [];
let firme = new Date();
let muto = false;

function rispondi(s: net.Socket) {
  let b = Buffer.alloc(0);
  let dati: Buffer[] = [];
  let i = -1;
  s.on('error', () => {});
  s.on('data', (d) => {
    b = Buffer.concat([b, d]);
    if (i < 0) {
      i = b.indexOf(0) + 1;
      if (!i) return void (i = -1);
      if (b.toString('latin1', 0, i) === 'zVERSION\0') return void s.end(`ClamAV 1.4.6/27500/${firme.toUTCString().replace(/^(\w+), (\d+) (\w+) (\d+) ([\d:]+) GMT$/, (_, g, n, m, a, o) => `${g} ${m} ${String(Number(n)).padStart(2)} ${o} ${a}`)}\0`);
    }
    for (;;) {
      if (b.length < i + 4) return;
      const n = b.readUInt32BE(i);
      if (b.length < i + 4 + n) return;
      if (!n) break;
      dati.push(b.subarray(i + 4, i + 4 + n));
      i += 4 + n;
    }
    const t = Buffer.concat(dati);
    dati = [];
    visti.push(t);
    s.end(muto ? 'INSTREAM: Can\'t allocate memory ERROR\0' : t.includes('VIRUS-DI-PROVA') ? 'stream: Win.Test.Prova FOUND\0' : t.includes('CHIUSO') ? 'stream: Heuristics.Encrypted.Zip FOUND\0' : 'stream: OK\0');
  });
}
async function api<T>(method: string, url: string, body?: unknown) {
  const r = await ctx.inject({ method, url, headers: { cookie, 'x-posta': '1', 'content-type': 'application/json' }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
async function metti(oggetto: string, corpo: string, testa = '') {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: EVA, pass: 'x' }, logger: false });
  await c.connect();
  await c.append('INBOX', Buffer.from(`${testa}From: Ditta <info@ditta.example>\nTo: ${EVA}\nSubject: ${oggetto}\nMIME-Version: 1.0\n${corpo}`.replaceAll('\n', '\r\n')));
  await c.logout();
}
const con = (nome: string, dati: string | Buffer) => `Content-Type: multipart/mixed; boundary=B\n\n--B\nContent-Type: text/plain\n\nIn allegato.\n--B\nContent-Type: application/octet-stream; name="${nome}"\nContent-Disposition: attachment; filename="${nome}"\nContent-Transfer-Encoding: base64\n\n${Buffer.from(dati).toString('base64').replace(/.{76}/g, '$&\n')}\n--B--\n`;
async function controlla(oggetto: string, once?: boolean) {
  const l = (await api<ListResponse>('GET', '/api/messages?q=' + encodeURIComponent(oggetto))).json.messages;
  const m = l.find((x) => x.subject === oggetto)!;
  const { accountId, folder, uid, uidValidity } = m;
  return api<MessageCheck>('POST', '/api/message/check', { accountId, folder, uid, uidValidity, once });
}
const testi = (c: MessageCheck, livello: string) => c.notes.filter((n) => n.level === livello).map((n) => n.text).join('\n');

describe('controllo di un messaggio', () => {
  beforeAll(async () => {
    clamd = net.createServer(rispondi);
    await new Promise<void>((ok) => clamd.listen(via, ok));
    ctx = new Motore({ POSTA_ANTIVIRUS: via });
    await ctx.avvia();
    cookie = await ctx.entra('eva');
    const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: EVA, password: 'x' });
    await metti('Pulito', con('nota.pdf', '%PDF-1.7 ' + 'a'.repeat(700_000)), 'Authentication-Results: mx.example.com; dmarc=pass header.from=ditta.example\n');
    await metti('Infetto', con('foto.jpg', 'x VIRUS-DI-PROVA'));
    await metti('Chiuso', con('dati.zip', 'CHIUSO'));
    await metti('Truffa', 'Content-Type: text/html; charset=utf-8\n\n<p>Conto bloccato: <a href="https://paypal.com.verifica.example/x">www.paypal.com</a></p>', 'Authentication-Results: mx.example.com; dmarc=fail header.from=ditta.example\n');
    const r = await api('POST', '/api/accounts', { name: 'Eva', displayName: 'Eva', email: EVA, color: '#3b82f6', imap: server(gm.imapPort), smtp: server(gm.smtpPort), appendSent: true });
    expect(r.status).toBe(200);
  });
  afterAll(async () => {
    await ctx.close();
    clamd.close();
    fs.rmSync(path.dirname(via), { recursive: true, force: true });
  });
  it('un messaggio normale è pulito, e all\'antivirus arrivano allegato e messaggio interi', async () => {
    visti = [];
    const r = (await controlla('Pulito')).json;
    expect(r.verdict).toBe('ok');
    expect(testi(r, 'ok')).toMatch(/verificato[\s\S]*Nessun virus noto/);
    expect(visti).toHaveLength(2);
    expect(visti[0]!.length).toBe(700_009);
    expect(visti[1]!.toString('latin1')).toContain('Subject: Pulito');
  });
  it('dice quale allegato è infetto, una volta sola', async () => {
    const r = (await controlla('Infetto')).json;
    expect(r.verdict).toBe('danger');
    expect(testi(r, 'danger')).toBe('Virus trovato in «foto.jpg»: Win.Test.Prova. Non aprirlo.');
  });
  it('ciò che non può guardare è da prendere con attenzione', async () => {
    const r = (await controlla('Chiuso')).json;
    expect([r.verdict, testi(r, 'warning')]).toEqual(['warning', '«dati.zip» è protetto da password: l\'antivirus non può guardarci dentro.']);
  });
  it('riconosce una truffa dal mittente e dai collegamenti', async () => {
    const r = (await controlla('Truffa')).json;
    expect(r.verdict).toBe('danger');
    expect(testi(r, 'danger')).toMatch(/fallito[\s\S]*finge di essere PayPal/);
  });
  it('aprendolo si controlla una volta sola, anche dopo un riavvio; un altro messaggio dello stesso mittente si controlla lo stesso', async () => {
    const prima = (await controlla('Infetto', true)).json;
    expect(prima.verdict).toBe('danger');
    visti = [];
    expect((await controlla('Infetto', true)).json).toEqual(prima);
    await ctx.ferma();
    await ctx.avvia();
    expect((await controlla('Infetto', true)).json).toEqual(prima);
    expect(visti).toHaveLength(0);
    // Same address and same Message-ID as one found clean: it must not pass for it.
    await metti('Buono', con('nota.txt', 'ciao'), 'Message-ID: <uguale@ditta.example>\n');
    await metti('Cattivo', con('nota.txt', 'VIRUS-DI-PROVA'), 'Message-ID: <uguale@ditta.example>\n');
    expect([(await controlla('Buono', true)).json.verdict, (await controlla('Cattivo', true)).json.verdict]).toEqual(['ok', 'danger']);
    // Asked explicitly, it's done again.
    visti = [];
    await controlla('Infetto');
    expect(visti.length).toBeGreaterThan(0);
    const salvati = ctx.righe('SELECT data FROM checks').map((r) => Buffer.from(r.data as Uint8Array).toString('latin1'));
    expect(salvati.length).toBeGreaterThan(2);
    expect(salvati.join()).not.toMatch(/foto\.jpg|ditta/);
  });
  it('un controllo rimasto a metà si rifà', async () => {
    await metti('Rimandato', con('nota.txt', 'ciao'));
    muto = true;
    expect((await controlla('Rimandato', true)).json.verdict).toBe('warning');
    muto = false;
    expect((await controlla('Rimandato', true)).json.verdict).toBe('ok');
  });
  it('se l\'antivirus è vecchio, guasto o spento lo dice invece di rassicurare', async () => {
    firme = new Date(Date.now() - 20 * 86_400_000);
    expect(testi((await controlla('Pulito')).json, 'warning')).toMatch(/fermo da (19|20) giorni/);
    muto = true;
    let r = (await controlla('Pulito')).json;
    expect([r.verdict, testi(r, 'warning')]).toEqual(['warning', expect.stringContaining('non risponde')]);
    await new Promise((ok) => clamd.close(ok));
    r = (await controlla('Pulito')).json;
    expect([r.verdict, testi(r, 'ok').includes('virus')]).toEqual(['warning', false]);
  });
  it('non controlla messaggi di altri', async () => {
    const m = (await api<ListResponse>('GET', '/api/messages')).json.messages[0]!;
    cookie = await ctx.entra('altra');
    expect((await api('POST', '/api/message/check', { accountId: m.accountId, folder: m.folder, uid: m.uid, uidValidity: m.uidValidity })).status).toBe(404);
  });
});
