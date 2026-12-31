import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import { Engine } from './engine.js';

/** Thousands of messages to sort at full speed, without the pauses of the real server, while someone reads the mail. */
const HOW_MANY = 4000;
const gm = inject('greenmail');
const ctx = new Engine({ POSTA_TEST_CATEGORIES: '1' });
const H = { 'x-posta': '1', 'content-type': 'application/json' };
const email = 'carico@example.com';
let cookie = '';
interface Topics {
  preparing: boolean;
  topics: { id: string; total: number; unread: number }[];
}
const server = (port: number) => ({ host: gm.host, port, tls: 'none' as const, user: email, password: 'pw' });
const ask = (method: string, url: string, payload?: unknown) =>
  ctx.inject({
    method,
    url,
    headers: { ...H, cookie },
    payload: payload === undefined ? undefined : JSON.stringify(payload),
  });
const memory = () => Number(/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${ctx.pid}/status`, 'utf8'))![1]) / 1024;
const cpu = () => {
  const p = fs.readFileSync(`/proc/${ctx.pid}/stat`, 'utf8').split(') ')[1]!.split(' ');
  return (Number(p[11]) + Number(p[12])) / 100;
};
const objects = [
  'La tua bolletta di marzo',
  'Il tuo ordine 12 è in consegna',
  'Bonifico eseguito',
  'Ci vediamo sabato',
  'Promemoria appuntamento',
];
const mail = (n: number) =>
  Buffer.from(
    `From: Mittente ${n % 300} <a@ditta${n % 300}.example>\r\nTo: ${email}\r\nSubject: ${objects[n % 5]}\r\nMessage-ID: <c${n}@example.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n${`Parola${n % 997} qualcosa da dire numero${n % 211}. `.repeat(40)}\r\n`,
  );
const median = (l: number[]) => [...l].sort((a, b) => a - b)[Math.floor(l.length / 2)]!;

/** All in a row without waiting for each answer: in order, and much quicker than one at a time. */
const fill = () =>
  new Promise<void>((done, no) => {
    const s = net.connect(gm.imapPort, gm.host);
    let queue = '';
    s.on('error', no);
    s.on('data', (d) => {
      queue = (queue + d.toString('latin1')).slice(-4000);
      if (/^\w+ (NO|BAD) .*$/m.test(queue)) {
        s.destroy();
        no(new Error(queue.slice(-300)));
      } else if (/^fine OK/m.test(queue)) {
        s.end();
        done();
      }
    });
    s.write(`a LOGIN "${email}" "x"\r\n`);
    for (let n = 0; n < HOW_MANY; n++) {
      const m = mail(n);
      s.write(`m${n} APPEND INBOX {${m.length}}\r\n`);
      s.write(m);
      s.write('\r\n');
    }
    s.write('fine NOOP\r\n');
  });

beforeAll(async () => {
  await ctx.startUp();
  cookie = await ctx.enter();
  await fill();
  // The mailbox itself must be right, or the counts below would say nothing about Posta.
  // It is filled on one connection: with several at once the fake server can list messages out of order, which no real one does.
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
  await c.mailboxOpen('INBOX');
  const received: { uid: number; oggetto?: string }[] = [];
  for await (const m of c.fetch('1:*', { uid: true, envelope: true }))
    received.push({ uid: m.uid, oggetto: m.envelope?.subject });
  expect(received.map((m) => m.oggetto?.slice(0, 10))).toEqual(
    Array.from({ length: HOW_MANY }, (_, n) => objects[n % 5]!.slice(0, 10)),
  );
  expect(received.every((m, i) => i === 0 || m.uid > received[i - 1]!.uid)).toBe(true);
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
  await ctx.stop('SIGTERM');
}, 240_000);
afterAll(() => ctx.close());

describe('tante mail da dividere', () => {
  it('finisce, chi legge non aspetta, memoria e spazio restano piccoli', async () => {
    await ctx.startUp();
    const [now, before] = [Date.now(), memory()];
    const times: Record<string, number[]> = { elenco: [], categorie: [], categoria: [] };
    let peak = before;
    const size = async (k: string, url: string) => {
      const t = performance.now();
      const r = await ask('GET', url);
      times[k]!.push(performance.now() - t);
      expect(r.statusCode, r.body).toBe(200);
      return r.body;
    };
    let t: Topics;
    do {
      t = JSON.parse(await size('categorie', '/api/topics')) as Topics;
      await size('elenco', '/api/messages?folder=INBOX&limit=50');
      await size('categoria', `/api/messages?folder=${encodeURIComponent('\\Topic:bills')}&limit=50`);
      peak = Math.max(peak, memory());
      if (Date.now() - now > 150_000) throw new Error(`non finisce: ${JSON.stringify(t)}`);
      await new Promise((r) => setTimeout(r, 200));
    } while (t.preparing);
    const seconds = (Date.now() - now) / 1000;
    await ctx.stop('SIGTERM');
    const db = new DatabaseSync(path.join(ctx.data, 'posta.db'), { readOnly: true });
    const rows = (db.prepare('SELECT COUNT(*) AS n FROM topic_links').get() as { n: number }).n;
    const byte = (
      db.prepare("SELECT SUM(pgsize) AS n FROM dbstat WHERE name LIKE 'topic_links%'").get() as
        { n: number } | undefined
    )?.n;
    const learnedSize = (db.prepare('SELECT LENGTH(data) AS n FROM topic_learned').get() as { n: number }).n;
    db.close();
    console.log(
      'CARICO',
      JSON.stringify({
        mail: HOW_MANY,
        secondi: seconds,
        memoriaPrima: Math.round(before),
        memoriaMassima: Math.round(peak),
        bytePerMail: byte && byte / HOW_MANY,
        imparatoKB: Math.round(learnedSize / 1024),
        giri: times.elenco!.length,
        ...Object.fromEntries(
          Object.entries(times).map(([k, l]) => [
            k,
            { median: Math.round(median(l)), maximum: Math.round(Math.max(...l)) },
          ]),
        ),
      }),
    );
    expect(rows).toBe(HOW_MANY);
    expect(t.topics.find((x) => x.id === 'bills')).toMatchObject({ total: HOW_MANY / 5, unread: HOW_MANY / 5 });
    expect(peak - before).toBeLessThan(120);
    expect(median(times.elenco!)).toBeLessThan(1000);
  }, 200_000);
  it('ferma non consuma niente', async () => {
    await ctx.startUp();
    await new Promise((r) => setTimeout(r, 8000));
    const [a, m] = [cpu(), memory()];
    await new Promise((r) => setTimeout(r, 10_000));
    console.log('A RIPOSO', JSON.stringify({ secondiDiProcessoreIn10: cpu() - a, memoria: Math.round(m) }));
    expect(cpu() - a).toBeLessThan(1);
  }, 60_000);
});
