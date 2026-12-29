import { ImapFlow } from 'imapflow';
import http from 'node:http';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, ListResponse, MessageDetail } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** What someone wanting to get in, read another's mail or stop the server would try. */
const gm = inject('greenmail');
const PW = 'cavallo batteria graffetta';
let ctx: Motore;

async function api<T = Record<string, unknown>>(method: string, url: string, body?: unknown, cookie = '', extra: Record<string, string> = {}) {
  const r = await ctx.inject({ method, url, headers: { cookie, 'x-posta': '1', 'content-type': 'application/json', ...extra }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: (r.body ? JSON.parse(r.body) : {}) as T, cookie: r.cookies[0]?.split(';')[0] ?? '', headers: r.headers };
}
const conta = (l: { status: number }[], s: number) => l.filter((r) => r.status === s).length;

describe('indovinare la password', () => {
  beforeAll(async () => {
    ctx = new Motore({ POSTA_SVILUPPO: '0', POSTA_REGISTRAZIONE: 'aperta', POSTA_PROXY: '1' });
    await ctx.avvia();
    expect((await api('POST', '/auth/password/register', { username: 'anna', password: PW }, '', { 'x-forwarded-for': '192.0.2.1' })).status).toBe(200);
  });
  afterAll(() => ctx.close());
  const entra = (ip: string, password: string, username = 'anna') => api('POST', '/auth/password/login', { username, password }, '', { 'x-forwarded-for': ip });

  it('tante richieste insieme non aggirano il limite', async () => {
    const r = await Promise.all(Array.from({ length: 60 }, () => entra('203.0.113.1', 'sbagliata')));
    expect([conta(r, 401), conta(r, 429)]).toEqual([10, 50]);
  });
  it('una rete IPv6 vale come un indirizzo solo', async () => {
    const r = await Promise.all(Array.from({ length: 30 }, (_, i) => entra(`2001:db8:1:2::${(i + 1).toString(16)}`, 'sbagliata')));
    expect(conta(r, 401)).toBe(10);
  });
  it('un indirizzo solo non può provare molti nomi', async () => {
    const r = await Promise.all(Array.from({ length: 40 }, (_, i) => entra('203.0.113.3', 'sbagliata', `utente${i}`)));
    expect(conta(r, 401)).toBe(30);
  });
  it('molti indirizzi insieme si fermano, ma il proprietario entra da dove è già entrato', async () => {
    const r = [];
    for (let i = 0; i < 12; i++) r.push(...(await Promise.all(Array.from({ length: 10 }, () => entra(`198.51.100.${i}`, 'sbagliata')))));
    expect(conta(r, 429)).toBeGreaterThan(0);
    expect((await entra('198.51.100.200', PW)).status).toBe(429);
    expect((await entra('192.0.2.1', PW)).status).toBe(200);
  });
  it('dice quanto aspettare e lascia un segno solo a chi è sotto attacco', async () => {
    const r = await entra('203.0.113.1', PW);
    expect(r.status).toBe(429);
    expect(String((r.json as { error: string }).error)).toMatch(/1[45] minuti/);
    const { cookie } = await entra('192.0.2.1', PW);
    const eventi = (await api<{ kind: string; failed: boolean }[]>('GET', '/api/security-events', undefined, cookie)).json;
    const blocchi = eventi.filter((e) => e.kind === 'login-blocked');
    expect(blocchi).toHaveLength(1);
    expect(blocchi[0]!.failed).toBe(true);
  });
  it('gli accessi riusciti non consumano tentativi', async () => {
    for (let i = 0; i < 14; i++) expect((await entra('192.0.2.1', PW)).status).toBe(200);
  });
});

describe('contro il server', () => {
  let a = '';
  let b = '';
  let casella: AccountView;
  const imap = () => {
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: 'vittima@example.com', pass: 'x' }, logger: false });
    c.on('error', () => {});
    return c;
  };
  const N = 200_000;
  const html: Record<string, string> = {
    'div annidati': '<div>'.repeat(N), 'b annidati': '<b>'.repeat(N), 'collegamenti annidati': '<a href="https://x.it">'.repeat(N / 4), 'formati misti': '<b><i><u><p>'.repeat(N / 8),
    'tabelle annidate': '<table><tr><td>'.repeat(N / 8), 'citazioni annidate': '<blockquote>x'.repeat(N), 'attributi a migliaia': `<p ${Array.from({ length: 100_000 }, (_, i) => `a${i}=1`).join(' ')}>x</p>`,
    'fogli di stile rotti': `<style>${'@media x{'.repeat(N)}</style>`, 'stili aperti': '<style>'.repeat(N), 'parentesi negli stili': `<p style="${'a:('.repeat(N)}">`, 'chiusure sbagliate': '<b>'.repeat(5000) + '</p></i>'.repeat(20_000),
    'minori': '<'.repeat(1_500_000),
  };
  const grezzo = (nome: string, corpo: string) => Buffer.from(`From: <attacco@example.org>\r\nTo: vittima@example.com\r\nSubject: ${nome}\r\nMessage-ID: <${nome.replace(/\W/g, '')}@x.example>\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n${corpo.replace(/.{900}/g, '$&\r\n')}\r\n`);

  beforeAll(async () => {
    ctx = new Motore();
    await ctx.avvia();
    a = await ctx.entra('vittima');
    b = await ctx.entra('intruso');
    const c = imap();
    await c.connect();
    for (const n of ['Sent', 'Drafts', 'Trash']) await c.mailboxCreate(n);
    for (const [n, h] of Object.entries(html)) await c.append('INBOX', grezzo(n, h));
    await c.append('INBOX', Buffer.from('From: amica@example.org\r\nTo: vittima@example.com\r\nSubject: Normale\r\nMessage-ID: <ok@x.example>\r\nContent-Type: text/html\r\n\r\n<p>Ciao</p>\r\n'));
    await c.logout();
    const s = (port: number) => ({ host: gm.host, port, tls: 'none' as const, user: 'vittima@example.com', password: 'x' });
    casella = (await api<AccountView>('POST', '/api/accounts', { name: 'Mia', displayName: '', email: 'vittima@example.com', color: '#112233', imap: s(gm.imapPort), smtp: s(gm.smtpPort), appendSent: true }, a)).json;
    expect(casella.id).toBeTruthy();
  });
  afterAll(() => ctx.close());

  it('un altro utente non arriva a nulla di mio, qualunque strada provi', async () => {
    const m = (await api<ListResponse>('GET', '/api/messages', undefined, a)).json.messages[0]!;
    const rif = { accountId: casella.id, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity };
    const q = new URLSearchParams({ ...rif, uid: String(m.uid) }).toString();
    const s = { host: 'example.com', port: 993, tls: 'tls', user: 'x', password: '' };
    const conto = { name: 'x', displayName: '', email: 'x@example.com', color: '#112233', imap: s, smtp: s, appendSent: true };
    for (const [metodo, url, corpo] of [
      ['GET', `/api/messages?accountId=${casella.id}`], ['GET', `/api/message?${q}`], ['GET', `/api/offline/message?${q}`], ['GET', `/api/attachment?${q}&index=0`], ['GET', `/api/attachment?${q}&part=1`],
      ['POST', '/api/messages/actions', { messages: [rif], action: { type: 'delete' } }], ['PUT', `/api/accounts/${casella.id}`, conto], ['DELETE', `/api/accounts/${casella.id}`],
      // Reusing someone else's saved password to try it on one's own server.
      ['POST', '/api/accounts/test', { id: casella.id, account: conto }],
    ] as const) expect((await api(metodo, url, corpo, b)).status, `${metodo} ${url}`).toBe(404);
    expect((await api<unknown[]>('GET', '/api/accounts', undefined, b)).json).toEqual([]);
    expect((await api('GET', `/api/messages?accountId=${casella.id}`, undefined, a)).status).toBe(200);
  });
  it('la password salvata non si può far spedire a un altro server', async () => {
    const { id, ...c } = casella;
    const altrove = { ...c, imap: { ...c.imap, host: 'attaccante.example', password: '' }, smtp: { ...c.smtp, password: '' } };
    for (const r of [await api('POST', '/api/accounts/test', { id, account: altrove }, a), await api('PUT', `/api/accounts/${id}`, altrove, a)]) expect(r).toMatchObject({ status: 400, json: { error: expect.stringContaining('scrivi di nuovo la password') } });
  });
  it('comandi nascosti nei nomi di cartella e nelle ricerche restano testo', async () => {
    for (const x of ['INBOX"\r\nP9 DELETE "INBOX', 'x\r\nA LOGOUT', '{5}\r\n', '"', '\\', '../../etc/passwd', '\u0000']) {
      expect([400, 502]).toContain((await api('GET', `/api/messages?accountId=${casella.id}&folder=${encodeURIComponent(x)}`, undefined, a)).json.errors ? 502 : 400);
      expect((await api('GET', `/api/messages?q=${encodeURIComponent(x)}`, undefined, a)).status).toBeLessThan(500);
    }
    expect((await api<ListResponse>('GET', '/api/messages', undefined, a)).json.messages.length).toBe(Object.keys(html).length + 1);
  });
  it('percorsi fuori dalla cartella dell\'app non esistono', async () => {
    for (const p of ['/../posta.db', '/..%2f..%2fposta.db', '/%2e%2e/%2e%2e/etc/passwd', '//etc/passwd', '/assets/../../posta.db', '/assets/..%5c..%5cposta.db']) {
      const stato = await new Promise<number>((ok, no) => http.get({ host: '127.0.0.1', port: new URL(ctx.base).port, path: p }, (r) => (r.resume(), ok(r.statusCode!))).on('error', no));
      expect([400, 404], p).toContain(stato);
    }
  });
  it('messaggi costruiti per bloccare il server: gli altri non se ne accorgono', async () => {
    const l = (await api<ListResponse>('GET', '/api/messages', undefined, a)).json.messages;
    let lento = 0;
    let finito = false;
    const altri = (async () => {
      while (!finito) {
        const t = performance.now();
        expect((await api('GET', '/api/me', undefined, b)).status).toBe(200);
        lento = Math.max(lento, performance.now() - t);
        await new Promise((r) => setTimeout(r, 25));
      }
    })();
    for (const nome of Object.keys(html)) {
      const m = l.find((x) => x.subject === nome)!;
      const t = performance.now();
      const r = await api<MessageDetail>('GET', `/api/message?${new URLSearchParams({ accountId: casella.id, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity })}`, undefined, a);
      const ms = Math.round(performance.now() - t);
      console.log(`${String(ms).padStart(6)} ms  ${nome}: ${r.json.html === null ? 'non mostrato' : 'mostrato'}`);
      expect(r.status, nome).toBe(200);
      expect(r.json.html !== null || r.json.text?.includes('non si può mostrare'), nome).toBe(true);
      expect(ms, nome).toBeLessThan(13_000);
    }
    finito = true;
    await altri;
    console.log(`richiesta più lenta di un altro utente: ${Math.round(lento)} ms`);
    expect(lento).toBeLessThan(1500);
  }, 180_000);
  it('una citazione bomba non parte e non ferma nulla', async () => {
    const form = new FormData();
    form.append('payload', JSON.stringify({ accountId: casella.id, to: 'x@example.org', cc: '', bcc: '', subject: 'x', html: '<div>'.repeat(N), inReplyTo: null, references: [], forwardFrom: null, replaceDraft: null, answering: null, undoSeconds: 0 }));
    const q = new Request('http://x/', { method: 'POST', body: form });
    const r = await ctx.inject({ method: 'POST', url: '/api/send', headers: { cookie: a, 'x-posta': '1', 'content-type': q.headers.get('content-type')! }, payload: Buffer.from(await q.arrayBuffer()) });
    expect([r.statusCode, r.body]).toEqual([400, expect.stringContaining('anomalo')]);
    expect((await api('GET', '/api/me', undefined, a)).status).toBe(200);
  });
});

describe('avvio', () => {
  it('dietro https impone al browser connessioni sempre cifrate', async () => {
    ctx = new Motore({ POSTA_SVILUPPO: '0', POSTA_INDIRIZZO: 'https://posta.example.com' });
    await ctx.avvia();
    expect((await api('GET', '/api/me')).headers['strict-transport-security']).toMatch(/max-age=\d{8}/);
    await ctx.close();
  });
  it('la modalità di sviluppo non parte fuori da questo computer', async () => {
    for (const env of [{ POSTA_INDIRIZZO: 'https://posta.example.com' }, { POSTA_ASCOLTO: '0.0.0.0:0' }]) {
      const m = new Motore(env);
      await expect(m.avvia()).rejects.toThrow(/solo su localhost/);
      await m.close();
    }
  });
});
