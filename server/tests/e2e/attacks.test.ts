import { ImapFlow } from 'imapflow';
import http from 'node:http';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, ListResponse, MessageDetail } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** What someone wanting to get in, read another's mail or stop the server would try. */
const gm = inject('greenmail');
const PW = 'cavallo batteria graffetta';
let ctx: Engine;

async function api<T = Record<string, unknown>>(
  method: string,
  url: string,
  body?: unknown,
  cookie = '',
  extra: Record<string, string> = {},
) {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', 'content-type': 'application/json', ...extra },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return {
    status: r.statusCode,
    json: (r.body ? JSON.parse(r.body) : {}) as T,
    cookie: r.cookies[0]?.split(';')[0] ?? '',
    headers: r.headers,
  };
}
const count = (l: { status: number }[], s: number) => l.filter((r) => r.status === s).length;

describe('indovinare la password', () => {
  beforeAll(async () => {
    ctx = new Engine({ POSTA_SVILUPPO: '0', POSTA_REGISTRAZIONE: 'aperta', POSTA_PROXY: '1' });
    await ctx.startUp();
    expect(
      (
        await api('POST', '/auth/password/register', { username: 'anna', password: PW }, '', {
          'x-forwarded-for': '192.0.2.1',
        })
      ).status,
    ).toBe(200);
  });
  afterAll(() => ctx.close());
  const enter = (ip: string, password: string, username = 'anna') =>
    api('POST', '/auth/password/login', { username, password }, '', { 'x-forwarded-for': ip });

  it('tante richieste insieme non aggirano il limite', async () => {
    const r = await Promise.all(Array.from({ length: 60 }, () => enter('203.0.113.1', 'sbagliata')));
    expect([count(r, 401), count(r, 429)]).toEqual([10, 50]);
  });
  it('una rete IPv6 vale come un indirizzo solo', async () => {
    const r = await Promise.all(
      Array.from({ length: 30 }, (_, i) => enter(`2001:db8:1:2::${(i + 1).toString(16)}`, 'sbagliata')),
    );
    expect(count(r, 401)).toBe(10);
  });
  it('un indirizzo solo non può provare molti nomi', async () => {
    const r = await Promise.all(Array.from({ length: 40 }, (_, i) => enter('203.0.113.3', 'sbagliata', `utente${i}`)));
    expect(count(r, 401)).toBe(30);
  });
  it('molti indirizzi insieme si fermano, ma il proprietario entra da dove è già entrato', async () => {
    const r = [];
    for (let i = 0; i < 12; i++)
      r.push(...(await Promise.all(Array.from({ length: 10 }, () => enter(`198.51.100.${i}`, 'sbagliata')))));
    expect(count(r, 429)).toBeGreaterThan(0);
    expect((await enter('198.51.100.200', PW)).status).toBe(429);
    expect((await enter('192.0.2.1', PW)).status).toBe(200);
  });
  it('dice quanto aspettare e lascia un segno solo a chi è sotto attacco', async () => {
    const r = await enter('203.0.113.1', PW);
    expect(r.status).toBe(429);
    expect(String((r.json as { error: string }).error)).toMatch(/1[45] minuti/);
    const { cookie } = await enter('192.0.2.1', PW);
    const events = (await api<{ kind: string; failed: boolean }[]>('GET', '/api/security-events', undefined, cookie))
      .json;
    const blocks = events.filter((e) => e.kind === 'login-blocked');
    expect(blocks).toHaveLength(1);
    expect(blocks[0]!.failed).toBe(true);
  });
  it('gli accessi riusciti non consumano tentativi', async () => {
    for (let i = 0; i < 14; i++) expect((await enter('192.0.2.1', PW)).status).toBe(200);
  });
});

describe('contro il server', () => {
  let a = '';
  let b = '';
  let mailbox: AccountView;
  const imap = () => {
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: 'vittima@example.com', pass: 'x' },
      logger: false,
    });
    c.on('error', () => {});
    return c;
  };
  const N = 200_000;
  const html: Record<string, string> = {
    'div annidati': '<div>'.repeat(N),
    'b annidati': '<b>'.repeat(N),
    'collegamenti annidati': '<a href="https://x.it">'.repeat(N / 4),
    'formati misti': '<b><i><u><p>'.repeat(N / 8),
    'tabelle annidate': '<table><tr><td>'.repeat(N / 8),
    'citazioni annidate': '<blockquote>x'.repeat(N),
    'attributi a migliaia': `<p ${Array.from({ length: 100_000 }, (_, i) => `a${i}=1`).join(' ')}>x</p>`,
    'fogli di stile rotti': `<style>${'@media x{'.repeat(N)}</style>`,
    'stili aperti': '<style>'.repeat(N),
    'parentesi negli stili': `<p style="${'a:('.repeat(N)}">`,
    'chiusure sbagliate': '<b>'.repeat(5000) + '</p></i>'.repeat(20_000),
    minori: '<'.repeat(1_500_000),
  };
  const rawText = (name: string, body: string) =>
    Buffer.from(
      `From: <attacco@example.org>\r\nTo: vittima@example.com\r\nSubject: ${name}\r\nMessage-ID: <${name.replace(/\W/g, '')}@x.example>\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n${body.replace(/.{900}/g, '$&\r\n')}\r\n`,
    );

  beforeAll(async () => {
    ctx = new Engine();
    await ctx.startUp();
    a = await ctx.enter('vittima');
    b = await ctx.enter('intruso');
    const c = imap();
    await c.connect();
    for (const n of ['Sent', 'Drafts', 'Trash']) await c.mailboxCreate(n);
    for (const [n, h] of Object.entries(html)) await c.append('INBOX', rawText(n, h));
    await c.append(
      'INBOX',
      Buffer.from(
        'From: amica@example.org\r\nTo: vittima@example.com\r\nSubject: Normale\r\nMessage-ID: <ok@x.example>\r\nContent-Type: text/html\r\n\r\n<p>Ciao</p>\r\n',
      ),
    );
    await c.logout();
    const s = (port: number) => ({
      host: gm.host,
      port,
      tls: 'none' as const,
      user: 'vittima@example.com',
      password: 'x',
    });
    mailbox = (
      await api<AccountView>(
        'POST',
        '/api/accounts',
        {
          name: 'Mia',
          displayName: '',
          email: 'vittima@example.com',
          color: '#112233',
          imap: s(gm.imapPort),
          smtp: s(gm.smtpPort),
          appendSent: true,
        },
        a,
      )
    ).json;
    expect(mailbox.id).toBeTruthy();
  });
  afterAll(() => ctx.close());

  it('un altro utente non arriva a nulla di mio, qualunque strada provi', async () => {
    const m = (await api<ListResponse>('GET', '/api/messages', undefined, a)).json.messages[0]!;
    const reference = { accountId: mailbox.id, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity };
    const q = new URLSearchParams({ ...reference, uid: String(m.uid) }).toString();
    const s = { host: 'example.com', port: 993, tls: 'tls', user: 'x', password: '' };
    const account = {
      name: 'x',
      displayName: '',
      email: 'x@example.com',
      color: '#112233',
      imap: s,
      smtp: s,
      appendSent: true,
    };
    for (const [method, url, body] of [
      ['GET', `/api/messages?accountId=${mailbox.id}`],
      ['GET', `/api/message?${q}`],
      ['GET', `/api/offline/message?${q}`],
      ['GET', `/api/attachment?${q}&index=0`],
      ['GET', `/api/attachment?${q}&part=1`],
      ['POST', '/api/messages/actions', { messages: [reference], action: { type: 'delete' } }],
      ['PUT', `/api/accounts/${mailbox.id}`, account],
      ['DELETE', `/api/accounts/${mailbox.id}`],
      // Reusing someone else's saved password to try it on one's own server.
      ['POST', '/api/accounts/test', { id: mailbox.id, account: account }],
    ] as const)
      expect((await api(method, url, body, b)).status, `${method} ${url}`).toBe(404);
    expect((await api<unknown[]>('GET', '/api/accounts', undefined, b)).json).toEqual([]);
    expect((await api('GET', `/api/messages?accountId=${mailbox.id}`, undefined, a)).status).toBe(200);
  });
  it('la password salvata non si può far spedire a un altro server', async () => {
    const { id, ...c } = mailbox;
    const elsewhere = {
      ...c,
      imap: { ...c.imap, host: 'attaccante.example', password: '' },
      smtp: { ...c.smtp, password: '' },
    };
    for (const r of [
      await api('POST', '/api/accounts/test', { id, account: elsewhere }, a),
      await api('PUT', `/api/accounts/${id}`, elsewhere, a),
    ])
      expect(r).toMatchObject({ status: 400, json: { error: expect.stringContaining('scrivi di nuovo la password') } });
  });
  it('comandi nascosti nei nomi di cartella e nelle ricerche restano testo', async () => {
    for (const x of [
      'INBOX"\r\nP9 DELETE "INBOX',
      'x\r\nA LOGOUT',
      '{5}\r\n',
      '"',
      '\\',
      '../../etc/passwd',
      '\u0000',
    ]) {
      expect([400, 502]).toContain(
        (await api('GET', `/api/messages?accountId=${mailbox.id}&folder=${encodeURIComponent(x)}`, undefined, a)).json
          .errors
          ? 502
          : 400,
      );
      expect((await api('GET', `/api/messages?q=${encodeURIComponent(x)}`, undefined, a)).status).toBeLessThan(500);
    }
    expect((await api<ListResponse>('GET', '/api/messages', undefined, a)).json.messages.length).toBe(
      Object.keys(html).length + 1,
    );
  });
  it("percorsi fuori dalla cartella dell'app non esistono", async () => {
    for (const p of [
      '/../posta.db',
      '/..%2f..%2fposta.db',
      '/%2e%2e/%2e%2e/etc/passwd',
      '//etc/passwd',
      '/assets/../../posta.db',
      '/assets/..%5c..%5cposta.db',
    ]) {
      const state = await new Promise<number>((ok, no) =>
        http
          .get({ host: '127.0.0.1', port: new URL(ctx.base).port, path: p }, (r) => (r.resume(), ok(r.statusCode!)))
          .on('error', no),
      );
      expect([400, 404], p).toContain(state);
    }
  });
  it('messaggi costruiti per bloccare il server: gli altri non se ne accorgono', async () => {
    const l = (await api<ListResponse>('GET', '/api/messages', undefined, a)).json.messages;
    let slow = 0;
    let finished = false;
    const others = (async () => {
      while (!finished) {
        const t = performance.now();
        expect((await api('GET', '/api/me', undefined, b)).status).toBe(200);
        slow = Math.max(slow, performance.now() - t);
        await new Promise((r) => setTimeout(r, 25));
      }
    })();
    for (const name of Object.keys(html)) {
      const m = l.find((x) => x.subject === name)!;
      const t = performance.now();
      const r = await api<MessageDetail>(
        'GET',
        `/api/message?${new URLSearchParams({ accountId: mailbox.id, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`,
        undefined,
        a,
      );
      const ms = Math.round(performance.now() - t);
      console.log(`${String(ms).padStart(6)} ms  ${name}: ${r.json.html === null ? 'non mostrato' : 'mostrato'}`);
      expect(r.status, name).toBe(200);
      expect(r.json.html !== null || r.json.text?.includes('non si può mostrare'), name).toBe(true);
      expect(ms, name).toBeLessThan(13_000);
    }
    finished = true;
    await others;
    console.log(`richiesta più lenta di un altro utente: ${Math.round(slow)} ms`);
    expect(slow).toBeLessThan(1500);
  }, 180_000);
  it('una citazione bomba non parte e non ferma nulla', async () => {
    const form = new FormData();
    form.append(
      'payload',
      JSON.stringify({
        accountId: mailbox.id,
        to: 'x@example.org',
        cc: '',
        bcc: '',
        subject: 'x',
        html: '<div>'.repeat(N),
        inReplyTo: null,
        references: [],
        forwardFrom: null,
        replaceDraft: null,
        answering: null,
        undoSeconds: 0,
      }),
    );
    const q = new Request('http://x/', { method: 'POST', body: form });
    const r = await ctx.inject({
      method: 'POST',
      url: '/api/send',
      headers: { cookie: a, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
      payload: Buffer.from(await q.arrayBuffer()),
    });
    expect([r.statusCode, r.body]).toEqual([400, expect.stringContaining('anomalo')]);
    expect((await api('GET', '/api/me', undefined, a)).status).toBe(200);
  });
});

describe('avvio', () => {
  it('dietro https impone al browser connessioni sempre cifrate', async () => {
    ctx = new Engine({ POSTA_SVILUPPO: '0', POSTA_INDIRIZZO: 'https://posta.example.com' });
    await ctx.startUp();
    expect((await api('GET', '/api/me')).headers['strict-transport-security']).toMatch(/max-age=\d{8}/);
    await ctx.close();
  });
  it('la modalità di sviluppo non parte fuori da questo computer', async () => {
    for (const env of [{ POSTA_INDIRIZZO: 'https://posta.example.com' }, { POSTA_ASCOLTO: '0.0.0.0:0' }]) {
      const m = new Engine(env);
      await expect(m.startUp()).rejects.toThrow(/solo su localhost/);
      await m.close();
    }
  });
});
