import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it, vi } from 'vitest';
import type { ListResponse, MessageCheck } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** The built-in antivirus, with the real separate processes and two rules of our own. */
const gm = inject('greenmail');
const IVO = 'ivo.antivirus@example.com';
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'regole-'));
let ctx: Engine;
let cookie = '';

async function api<T>(method: string, url: string, body?: unknown) {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', 'content-type': 'application/json' },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
async function put(
  subject: string,
  attachments: [string, string | Buffer][],
  from = 'info@ditta.example',
  headers = '',
) {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: IVO, pass: 'x' },
    logger: false,
  });
  await c.connect();
  const parts = attachments
    .map(
      ([n, d]) =>
        `--B\nContent-Type: application/octet-stream; name="${n}"\nContent-Disposition: attachment; filename="${n}"\nContent-Transfer-Encoding: base64\n\n${Buffer.from(d).toString('base64').replace(/.{76}/g, '$&\n')}\n`,
    )
    .join('');
  await c.append(
    'INBOX',
    Buffer.from(
      `${headers}From: Ditta <${from}>\nTo: ${IVO}\nSubject: ${subject}\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=B\n\n--B\nContent-Type: text/plain\n\nIn allegato.\n${parts}--B--\n`.replaceAll(
        '\n',
        '\r\n',
      ),
    ),
  );
  await c.logout();
}
/** `wrong`: says so of its warnings, or takes it back. */
async function check(subject: string, wrong?: boolean) {
  const m = (await api<ListResponse>('GET', '/api/messages?q=' + encodeURIComponent(subject))).json.messages.find(
    (x) => x.subject === subject,
  )!;
  return (
    await api<MessageCheck>('POST', wrong === undefined ? '/api/message/check' : '/api/message/check/wrong', {
      wrong,
      accountId: m.accountId,
      folder: m.folder,
      uid: m.uid,
      uidValidity: m.uidValidity,
    })
  ).json;
}
const texts = (c: MessageCheck, level: string) =>
  c.notes
    .filter((n) => n.level === level)
    .map((n) => n.text)
    .join('\n');

describe('antivirus integrato', () => {
  beforeAll(async () => {
    const f = path.join(dir, 'regole.yar');
    fs.writeFileSync(
      f,
      'import "pe"\nrule Finto_Virus { meta: score = 90 strings: $a = "FINTO-VIRUS" condition: $a }\nrule Rotta { condition: niente }\nrule SUSP_Strano { strings: $a = "FORSE-STRANO" condition: $a and not pe.is_pe }\n',
    );
    ctx = new Engine({ POSTA_TEST_VIRUS: f });
    await ctx.startUp();
    cookie = await ctx.enter('ivo');
    const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: IVO, password: 'x' });
    await put('Pulita', [['nota.pdf', '%PDF-1.7 ' + 'a'.repeat(3_000_000)]]);
    await put('Contagiata', [
      ['nota.txt', 'ciao'],
      ['fattura.doc', 'x FINTO-VIRUS y'],
    ]);
    await put('Dubbia', [
      ['dati.bin', 'x FORSE-STRANO y'],
      ['modulo.pdf', '%PDF-1.7 <</OpenAction 1 0 R>> <</S/JavaScript/JS(x)>>'],
    ]);
    await put('Contagiata di nuovo', [['altra.doc', 'x FINTO-VIRUS y']], 'x@altrove.example');
    await put('Contagiata ancora', [['nuova.doc', 'z FINTO-VIRUS z']]);
    const real = 'Authentication-Results: mx.example.com; dmarc=pass header.from=studio.example\n';
    await put('Relazione di marzo', [['a.bin', 'a FORSE-STRANO']], 'info@studio.example', real);
    await put('Relazione di aprile', [['b.bin', 'b FORSE-STRANO']], 'segreteria@studio.example', real);
    await put('Relazione di maggio', [['c.bin', 'c FORSE-STRANO']], 'info@studio.example');
    expect(
      (
        await api('POST', '/api/accounts', {
          name: 'Ivo',
          displayName: 'Ivo',
          email: IVO,
          color: '#3b82f6',
          imap: server(gm.imapPort),
          smtp: server(gm.smtpPort),
          appendSent: true,
        })
      ).status,
    ).toBe(200);
    await vi.waitFor(
      () => expect(fs.readdirSync(path.join(ctx.data, 'antivirus')).some((x) => x.endsWith('.bin'))).toBe(true),
      { timeout: 20_000, interval: 100 },
    );
  });
  afterAll(async () => {
    await ctx.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });
  it('un allegato normale è pulito', async () => {
    const r = await check('Pulita');
    expect(texts(r, 'ok')).toContain("Nessun virus noto nel messaggio e nell'allegato");
    expect(r.blocked).toBeUndefined();
  });
  it('quello con un virus è bloccato, gli altri no', async () => {
    const r = await check('Contagiata');
    expect([r.verdict, r.blocked]).toEqual(['danger', ['fattura.doc']]);
    expect(texts(r, 'danger')).toBe('Virus trovato in «fattura.doc»: Finto_Virus. Non aprirlo.');
  });
  it('un sospetto avvisa e basta', async () => {
    const r = await check('Dubbia');
    expect([r.verdict, r.blocked]).toEqual(['warning', undefined]);
    expect(texts(r, 'warning')).toMatch(/dati\.bin[\s\S]*SUSP_Strano/);
    expect(texts(r, 'warning')).toContain('«modulo.pdf» esegue uno script');
  });
  it('un avviso segnalato come sbagliato non torna, né per quel file né per quelli simili', async () => {
    expect((await check('Pulita')).reported).toBeUndefined();
    expect(await check('Contagiata')).toMatchObject({ verdict: 'danger', reported: false });
    let r = await check('Contagiata', true);
    expect(r).toMatchObject({ verdict: 'ok', reported: true });
    expect(r.blocked).toBeUndefined();
    expect(texts(r, 'info')).toContain('Hai segnalato questo avviso come sbagliato: Virus trovato in «fattura.doc»');
    // What it learns from stays on the server.
    expect(JSON.stringify(r)).not.toMatch(/basis|about|print/);
    // The same file from someone else; another one with the same virus stays blocked.
    expect(await check('Contagiata di nuovo')).toMatchObject({ verdict: 'ok', reported: true });
    expect(await check('Contagiata ancora')).toMatchObject({ verdict: 'danger', blocked: ['nuova.doc'] });

    expect((await check('Relazione di marzo')).verdict).toBe('warning');
    expect((await check('Relazione di marzo', true)).verdict).toBe('ok');
    r = await check('Relazione di aprile');
    expect(r).toMatchObject({ verdict: 'ok', reported: false });
    expect(texts(r, 'info')).toContain('Somiglia a un avviso che hai segnalato come sbagliato');
    // Nothing says this one really comes from them.
    expect((await check('Relazione di maggio')).verdict).toBe('warning');

    expect(await check('Contagiata', false)).toMatchObject({ verdict: 'danger', reported: false });
    expect((await check('Relazione di marzo', false)).verdict).toBe('warning');
    expect((await check('Relazione di aprile')).verdict).toBe('warning');
  });
});
