import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import { Motore } from './engine.js';

/** Thousands of messages to sort at full speed, without the pauses of the real server, while someone reads the mail. */
const QUANTE = 4000;
const gm = inject('greenmail');
const ctx = new Motore({ POSTA_PROVA_CATEGORIE: '1' });
const H = { 'x-posta': '1', 'content-type': 'application/json' };
const email = 'carico@example.com';
let cookie = '';
interface Topics { preparing: boolean; topics: { id: string; total: number; unread: number }[] }
const server = (port: number) => ({ host: gm.host, port, tls: 'none' as const, user: email, password: 'pw' });
const chiedi = (method: string, url: string, payload?: unknown) => ctx.inject({ method, url, headers: { ...H, cookie }, payload: payload === undefined ? undefined : JSON.stringify(payload) });
const memoria = () => Number(/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${ctx.pid}/status`, 'utf8'))![1]) / 1024;
const processore = () => { const p = fs.readFileSync(`/proc/${ctx.pid}/stat`, 'utf8').split(') ')[1]!.split(' '); return (Number(p[11]) + Number(p[12])) / 100; };
const oggetti = ['La tua bolletta di marzo', 'Il tuo ordine 12 è in consegna', 'Bonifico eseguito', 'Ci vediamo sabato', 'Promemoria appuntamento'];
const mail = (n: number) => Buffer.from(`From: Mittente ${n % 300} <a@ditta${n % 300}.example>\r\nTo: ${email}\r\nSubject: ${oggetti[n % 5]}\r\nMessage-ID: <c${n}@example.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n${`Parola${n % 997} qualcosa da dire numero${n % 211}. `.repeat(40)}\r\n`);
const mediana = (l: number[]) => [...l].sort((a, b) => a - b)[Math.floor(l.length / 2)]!;

/** All in a row without waiting for each answer: in order, and much quicker than one at a time. */
const riempi = () => new Promise<void>((fatto, no) => {
  const s = net.connect(gm.imapPort, gm.host);
  let coda = '';
  s.on('error', no);
  s.on('data', (d) => {
    coda = (coda + d.toString('latin1')).slice(-4000);
    if (/^\w+ (NO|BAD) .*$/m.test(coda)) { s.destroy(); no(new Error(coda.slice(-300))); }
    else if (/^fine OK/m.test(coda)) { s.end(); fatto(); }
  });
  s.write(`a LOGIN "${email}" "x"\r\n`);
  for (let n = 0; n < QUANTE; n++) { const m = mail(n); s.write(`m${n} APPEND INBOX {${m.length}}\r\n`); s.write(m); s.write('\r\n'); }
  s.write('fine NOOP\r\n');
});

beforeAll(async () => {
  await ctx.avvia();
  cookie = await ctx.entra();
  await riempi();
  // The mailbox itself must be right, or the counts below would say nothing about Posta.
  // It is filled on one connection: with several at once the fake server can list messages out of order, which no real one does.
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: email, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  await c.mailboxOpen('INBOX');
  const visti: { uid: number; oggetto?: string }[] = [];
  for await (const m of c.fetch('1:*', { uid: true, envelope: true })) visti.push({ uid: m.uid, oggetto: m.envelope?.subject });
  expect(visti.map((m) => m.oggetto?.slice(0, 10))).toEqual(Array.from({ length: QUANTE }, (_, n) => oggetti[n % 5]!.slice(0, 10)));
  expect(visti.every((m, i) => i === 0 || m.uid > visti[i - 1]!.uid)).toBe(true);
  await c.logout();
  const r = await chiedi('POST', '/api/accounts', { name: 'a', displayName: 'a', email, color: '#123456', imap: server(gm.imapPort), smtp: server(gm.smtpPort), appendSent: false });
  expect(r.statusCode, r.body).toBe(200);
  await ctx.ferma('SIGTERM');
}, 240_000);
afterAll(() => ctx.close());

describe('tante mail da dividere', () => {
  it('finisce, chi legge non aspetta, memoria e spazio restano piccoli', async () => {
    await ctx.avvia();
    const [ora, prima] = [Date.now(), memoria()];
    const tempi: Record<string, number[]> = { elenco: [], categorie: [], categoria: [] };
    let massima = prima;
    const misura = async (k: string, url: string) => { const t = performance.now(); const r = await chiedi('GET', url); tempi[k]!.push(performance.now() - t); expect(r.statusCode, r.body).toBe(200); return r.body; };
    let t: Topics;
    do {
      t = JSON.parse(await misura('categorie', '/api/topics')) as Topics;
      await misura('elenco', '/api/messages?folder=INBOX&limit=50');
      await misura('categoria', `/api/messages?folder=${encodeURIComponent('\\Topic:bills')}&limit=50`);
      massima = Math.max(massima, memoria());
      if (Date.now() - ora > 150_000) throw new Error(`non finisce: ${JSON.stringify(t)}`);
      await new Promise((r) => setTimeout(r, 200));
    } while (t.preparing);
    const secondi = (Date.now() - ora) / 1000;
    await ctx.ferma('SIGTERM');
    const db = new DatabaseSync(path.join(ctx.dati, 'posta.db'), { readOnly: true });
    const righe = (db.prepare('SELECT COUNT(*) AS n FROM topic_links').get() as { n: number }).n;
    const byte = (db.prepare("SELECT SUM(pgsize) AS n FROM dbstat WHERE name LIKE 'topic_links%'").get() as { n: number } | undefined)?.n;
    const imparato = (db.prepare('SELECT LENGTH(data) AS n FROM topic_learned').get() as { n: number }).n;
    db.close();
    console.log('CARICO', JSON.stringify({ mail: QUANTE, secondi, memoriaPrima: Math.round(prima), memoriaMassima: Math.round(massima), bytePerMail: byte && byte / QUANTE, imparatoKB: Math.round(imparato / 1024), giri: tempi.elenco!.length,
      ...Object.fromEntries(Object.entries(tempi).map(([k, l]) => [k, { mediana: Math.round(mediana(l)), massimo: Math.round(Math.max(...l)) }])) }));
    expect(righe).toBe(QUANTE);
    expect(t.topics.find((x) => x.id === 'bills')).toMatchObject({ total: QUANTE / 5, unread: QUANTE / 5 });
    expect(massima - prima).toBeLessThan(120);
    expect(mediana(tempi.elenco!)).toBeLessThan(1000);
  }, 200_000);
  it('ferma non consuma niente', async () => {
    await ctx.avvia();
    await new Promise((r) => setTimeout(r, 8000));
    const [a, m] = [processore(), memoria()];
    await new Promise((r) => setTimeout(r, 10_000));
    console.log('A RIPOSO', JSON.stringify({ secondiDiProcessoreIn10: processore() - a, memoria: Math.round(m) }));
    expect(processore() - a).toBeLessThan(1);
  }, 60_000);
});
