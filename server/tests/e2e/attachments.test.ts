import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AttachedMessage, InvoiceView, ListResponse, MessageDetail } from '../../../webui/shared/types.js';
import { Engine, fakeSmtp } from './engine.js';

/** Attachments read inside Posta: messages (.eml), also one inside another, and PDF files. */
const gm = inject('greenmail');
const IDA = 'ida.allegati@example.com';
let ctx: Engine;
let cookie = '';
let q = '';
let indexes: Record<string, number> = {};

const take = (url: string) => ctx.inject({ method: 'GET', url, headers: { cookie, 'x-posta': '1' } });
const eml = async (extra: string) => {
  const r = await take(`/api/attachment/message?${q}&${extra}`);
  return { status: r.statusCode, json: JSON.parse(r.body) as AttachedMessage };
};
const part = (kind: string, name: string, data: string) =>
  `--F\nContent-Type: ${kind}; name="${name}"\nContent-Disposition: attachment; filename="${name}"\nContent-Transfer-Encoding: base64\n\n${Buffer.from(data.replaceAll('\n', '\r\n')).toString('base64')}\n`;

const INVOICE = readFileSync('server/tests/invoices/fatturapa.xml', 'utf8');
const INSIDE =
  'From: Carla <carla@example.com>\nTo: Dino <dino@example.com>\nSubject: Il più interno\nContent-Type: text/plain; charset=utf-8\n\nIn fondo a tutto.\n';
const OUTSIDE = `From: Bruno Bianchi <bruno@example.com>
To: Anna <anna@example.com>
Cc: carla@example.com
Subject: =?utf-8?Q?Perch=C3=A9_no?=
Date: Tue, 3 Mar 2026 10:00:00 +0100
MIME-Version: 1.0
Content-Type: multipart/mixed; boundary=D

--D
Content-Type: text/html; charset=utf-8

<p onclick="male()">Ciao <b>Anna</b></p><script>male()</script><img src="https://immagini.example/foto.png" width="200" height="100">
--D
Content-Type: application/octet-stream; name="interno.eml"
Content-Disposition: attachment; filename="interno.eml"
Content-Transfer-Encoding: base64

${Buffer.from(INSIDE.replaceAll('\n', '\r\n')).toString('base64')}
--D
Content-Type: text/plain; name="nota.txt"
Content-Disposition: attachment; filename="nota.txt"

solo una nota
--D--
`;

describe('allegati da leggere qui', () => {
  beforeAll(async () => {
    ctx = new Engine({});
    await ctx.startUp();
    cookie = await ctx.enter('ida');
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: IDA, pass: 'x' },
      logger: false,
    });
    await c.connect();
    const text = `From: Ditta <info@ditta.example>\nTo: ${IDA}\nSubject: Con allegati\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=F\n\n--F\nContent-Type: text/plain\n\nIn allegato.\n${part('application/octet-stream', 'inoltrato.eml', OUTSIDE)}${part('application/octet-stream', 'conto.pdf', '%PDF-1.7 finto')}${part('application/pdf', 'falso.pdf', '<html><script>male()</script></html>')}${part('application/octet-stream', 'IT01234567890_00001.xml', INVOICE)}--F--\n`;
    await c.append('INBOX', Buffer.from(text.replaceAll('\n', '\r\n')));
    await c.logout();
    const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: IDA, password: 'x' });
    const r = await ctx.inject({
      method: 'POST',
      url: '/api/accounts',
      headers: { cookie, 'x-posta': '1', 'content-type': 'application/json' },
      payload: JSON.stringify({
        name: 'Ida',
        displayName: 'Ida',
        email: IDA,
        color: '#3b82f6',
        imap: server(gm.imapPort),
        smtp: server(gm.smtpPort),
        appendSent: true,
      }),
    });
    expect(r.statusCode).toBe(200);
    const m = (JSON.parse((await take('/api/messages?q=Con%20allegati')).body) as ListResponse).messages[0]!;
    q = new URLSearchParams({
      accountId: m.accountId,
      folder: m.folder,
      uid: String(m.uid),
      uidValidity: m.uidValidity,
    }).toString();
    const d = JSON.parse((await take(`/api/message?${q}`)).body) as MessageDetail;
    indexes = Object.fromEntries(d.attachments.map((a) => [a.filename, a.index]));
    expect(Object.keys(indexes)).toEqual(['inoltrato.eml', 'conto.pdf', 'falso.pdf', 'IT01234567890_00001.xml']);
    expect(d.attachments.map((a) => !!a.invoice)).toEqual([false, false, false, true]);
  });
  afterAll(() => ctx?.close());

  it('un messaggio allegato si legge ripulito, con le immagini esterne ferme', async () => {
    const { status, json: m } = await eml(`index=${indexes['inoltrato.eml']}`);
    expect(status).toBe(200);
    expect(m).toMatchObject({
      subject: 'Perché no',
      date: '2026-03-03T09:00:00.000Z',
      remoteContentBlocked: 1,
      remoteContentLoaded: false,
    });
    expect(m.from[0]).toMatchObject({ name: 'Bruno Bianchi', address: 'bruno@example.com' });
    expect([m.to[0]!.address, m.cc[0]!.address]).toEqual(['anna@example.com', 'carla@example.com']);
    expect(m.html).toContain('<b>Anna</b>');
    expect(m.html).not.toMatch(/male|script|onclick|immagini\.example/);
    expect(m.attachments.map((a) => a.filename)).toEqual(['interno.eml', 'nota.txt']);
  });
  it('anche i suoi allegati si leggono e si scaricano', async () => {
    const i = `index=${indexes['inoltrato.eml']}`;
    const m = (await eml(`${i}&inside=0`)).json;
    expect([m.subject, m.text?.trim(), m.html]).toEqual(['Il più interno', 'In fondo a tutto.', null]);
    const note = await take(`/api/attachment?${q}&${i}&inside=1`);
    expect([note.statusCode, note.body.trim(), note.headers['content-type']]).toEqual([
      200,
      'solo una nota',
      'application/octet-stream',
    ]);
    expect(note.headers['content-disposition']).toContain('nota.txt');
  });
  it('percorsi sbagliati e file che non sono messaggi sono rifiutati', async () => {
    const i = `index=${indexes['inoltrato.eml']}`;
    expect((await eml(`${i}&inside=9`)).status).toBe(404);
    expect((await eml(`${i}&inside=x`)).status).toBe(400);
    expect((await eml(`${i}&inside=${Array(9).fill('0').join('.')}`)).status).toBe(400);
    expect((await eml(`${i}&inside=1`)).status).toBe(400);
    expect((await eml(`index=${indexes['conto.pdf']}`)).status).toBe(400);
    expect((await ctx.inject({ method: 'GET', url: `/api/attachment/message?${q}&${i}` })).statusCode).toBe(401);
  });
  it('una PEC dice che cos’è, e il messaggio vero si legge dalla sua busta', async () => {
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: IDA, pass: 'x' },
      logger: false,
    });
    await c.connect();
    const envelope = `X-Trasporto: posta-certificata\nFrom: "Per conto di: bruno@example.com" <posta-certificata@pec.aruba.it>\nTo: ${IDA}\nSubject: POSTA CERTIFICATA: prova\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=F\n\n--F\nContent-Type: text/plain\n\nMessaggio di posta certificata\n${part('application/xml', 'daticert.xml', '<postacert/>')}${part('message/rfc822', 'postacert.eml', OUTSIDE)}--F--\n`;
    await c.append('INBOX', Buffer.from(envelope.replaceAll('\n', '\r\n')));
    await c.logout();
    const m = (JSON.parse((await take('/api/messages?fresh=1&q=CERTIFICATA')).body) as ListResponse).messages[0]!;
    // Two addresses in the sender are how certified mail works: not a reason to call it spam.
    expect(m.spam).toBeUndefined();
    const here = new URLSearchParams({
      accountId: m.accountId,
      folder: m.folder,
      uid: String(m.uid),
      uidValidity: m.uidValidity,
    }).toString();
    const d = JSON.parse((await take(`/api/message?${here}`)).body) as MessageDetail;
    expect(d.pec).toEqual({ kind: 'message' });
    const eml = d.attachments.find((a) => a.filename === 'postacert.eml')!;
    const real = JSON.parse((await take(`/api/attachment/message?${here}&index=${eml.index}`)).body) as AttachedMessage;
    expect([real.subject, real.from[0]!.address]).toEqual(['Perché no', 'bruno@example.com']);
  });
  it('un PDF si mostra solo dentro la nostra pagina, e solo se lo è davvero', async () => {
    const r = await take(`/api/attachment?${q}&index=${indexes['conto.pdf']}&view=pdf`);
    expect([r.statusCode, r.headers['content-type'], r.headers['content-disposition']]).toEqual([
      200,
      'application/pdf',
      'inline',
    ]);
    expect([
      r.headers['x-frame-options'],
      r.headers['content-security-policy'],
      r.headers['x-content-type-options'],
    ]).toEqual(['SAMEORIGIN', "frame-ancestors 'self'", 'nosniff']);
    const forged = await take(`/api/attachment?${q}&index=${indexes['falso.pdf']}&view=pdf`);
    expect([forged.statusCode, forged.headers['content-type']]).toEqual([415, 'text/plain; charset=utf-8']);
    expect(forged.body).not.toContain('script');
    // Without asking for it, everything stays a download.
    const down = await take(`/api/attachment?${q}&index=${indexes['conto.pdf']}`);
    expect([down.headers['content-type'], down.headers['x-frame-options']]).toEqual([
      'application/octet-stream',
      'DENY',
    ]);
    expect((await take(`/api/attachment?${q}&index=99&view=pdf`)).statusCode).toBe(404);
  });
  it('una fattura elettronica arriva già in voci, nella lingua di chi legge', async () => {
    const i = indexes['IT01234567890_00001.xml'];
    const r = await take(`/api/attachment/invoice?${q}&index=${i}`);
    expect(r.statusCode).toBe(200);
    const v = JSON.parse(r.body) as { invoices: InvoiceView[]; warning: string };
    expect(v.invoices).toHaveLength(1);
    expect(v.invoices[0]).toMatchObject({
      title: 'Fattura 12/A',
      date: '27/12/2026',
      total: '134,20\u00a0€',
      format: 'FatturaPA',
      signed: false,
    });
    expect(v.invoices[0]!.sections[0]).toMatchObject({
      title: 'Chi vende',
      rows: expect.arrayContaining([{ label: 'Nome', value: 'Bottega Verdi S.r.l.' }]),
    });
    const en = await ctx.inject({
      method: 'GET',
      url: `/api/attachment/invoice?${q}&index=${i}`,
      headers: { cookie, 'x-posta': '1', 'x-lingua': 'en' },
    });
    expect(JSON.parse(en.body).invoices[0].title).toBe('Invoice 12/A');
    expect((await take(`/api/attachment/invoice?${q}&index=${indexes['conto.pdf']}`)).statusCode).toBe(400);
    expect((await ctx.inject({ method: 'GET', url: `/api/attachment/invoice?${q}&index=${i}` })).statusCode).toBe(401);
  });
  it('tutti gli allegati in un archivio, dentro una cartella con l’oggetto', async () => {
    const z = await take(
      `/api/attachments/zip?${q}&all=${Object.values(indexes).join(',')}&name=${encodeURIComponent('Re: Con allegati')}`,
    );
    expect([z.statusCode, z.headers['content-type']]).toEqual([200, 'application/zip']);
    const f = join(mkdtempSync(join(tmpdir(), 'zip-')), 'a.zip');
    writeFileSync(f, z.rawPayload);
    // Read by somebody else's program, checksums included.
    const l = execFileSync('unzip', ['-t', f], { encoding: 'utf8' });
    expect(l).toContain('No errors detected');
    for (const n of Object.keys(indexes)) expect(l).toContain(`Re_ Con allegati/${n}`);
    for (const x of ['', 'x', '99', 'p9..9'])
      expect((await take(`/api/attachments/zip?${q}&all=${x}&name=x`)).statusCode).toBeGreaterThanOrEqual(400);
  });
  it('gli allegati troppo pesanti per la casella sono fermati prima di partire', async () => {
    // A mail server that takes messages of 8 MB: attachments grow by about a third inside them.
    const smtp = await fakeSmtp(0, '250 preso', 8_000_000);
    const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: IDA, password: 'x' });
    const latest = await ctx.inject({
      method: 'POST',
      url: '/api/accounts',
      headers: { cookie, 'x-posta': '1', 'content-type': 'application/json' },
      payload: JSON.stringify({
        name: 'Stretta',
        displayName: '',
        email: 'stretta@example.com',
        color: '#3b82f6',
        imap: server(gm.imapPort),
        smtp: server(smtp.port),
        appendSent: false,
      }),
    });
    const accountId = (JSON.parse(latest.body) as { id: string }).id;
    const limit = (JSON.parse((await take(`/api/send-limit?accountId=${accountId}`)).body) as { files: number }).files;
    expect(limit).toBeGreaterThan(5_500_000);
    expect(limit).toBeLessThan(6_000_000);
    expect((await take('/api/send-limit?accountId=di-un-altro')).statusCode).toBe(404);
    const send = async (subject: string, weights: number[]) => {
      const f = new FormData();
      f.append(
        'payload',
        JSON.stringify({
          accountId,
          to: IDA,
          cc: '',
          bcc: '',
          subject: subject,
          html: '<p>x</p>',
          inReplyTo: null,
          references: [],
          forwardFrom: null,
          replaceDraft: null,
        }),
      );
      weights.forEach((n, i) => f.append('files', new Blob([Buffer.alloc(n, 7)]), `f${i}.bin`));
      const r = new Response(f);
      return ctx.inject({
        method: 'POST',
        url: '/api/send',
        headers: { cookie, 'x-posta': '1', 'content-type': r.headers.get('content-type')! },
        payload: Buffer.from(await r.arrayBuffer()),
      });
    };
    const no = await send('Troppo', [limit - 1000, 1001]);
    expect(no.statusCode).toBe(400);
    expect(no.body).toMatch(/5\.5 MB/);
    expect((await send('Giusto', [limit - 1000, 1000])).statusCode).toBe(200);
    smtp.close();
  }, 60_000);
});
