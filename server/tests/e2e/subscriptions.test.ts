import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it, vi } from 'vitest';
import type {
  AccountView,
  ListResponse,
  MessageDetail,
  SubscriptionSender,
  SubscriptionsResponse,
  UndoInfo,
} from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** The subscriptions page, against a real IMAP server: two mailboxes, lists, normal mail. */
const gm = inject('greenmail');
const ONE = 'iscritta@example.com';
const TWO = 'iscritta2@example.com';
const ONE_CLICK = 'List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n';
let ctx: Engine;
let cookie = '';
const id: Record<string, string> = {};

async function api<T>(
  method: 'GET' | 'POST',
  url: string,
  body?: unknown,
  c = cookie,
): Promise<{ status: number; json: T }> {
  const res = await ctx.inject({
    method,
    url,
    headers: { cookie: c, 'x-posta': '1', ...(body ? { 'content-type': 'application/json' } : {}) },
    payload: body ? JSON.stringify(body) : undefined,
  });
  return { status: res.statusCode, json: JSON.parse(res.body) as T };
}
let n = 0;
/** Days of two months ago: senders silent for a year aren't listed. */
const today = new Date();
const dateOn = (day: number, yearsAgo = 0) =>
  new Date(Date.UTC(today.getUTCFullYear() - yearsAgo, today.getUTCMonth() - 2, day, 9));
async function put(
  mailbox: string,
  l: {
    from: string;
    h?: string;
    day: number;
    /** Years ago it was written. */ years?: number;
    /** Years ago it reached this mailbox, if different. */ copiedOne?: number;
    /** Written this many days from now. */ between?: number;
  }[],
) {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: mailbox, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  await c.connect();
  await c.mailboxCreate('Trash').catch(() => {});
  for (const m of l) {
    const when = m.between !== undefined ? new Date(Date.now() + m.between * 86_400_000) : dateOn(m.day, m.years);
    await c.append(
      'INBOX',
      Buffer.from(
        `${m.h ?? ''}From: ${m.from}\r\nTo: ${mailbox}\r\nSubject: Prova ${++n}\r\nDate: ${when.toUTCString()}\r\nMessage-ID: <iscrizioni-${n}@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nciao\r\n`,
      ),
      [],
      m.between !== undefined ? when : dateOn(m.day, m.copiedOne ?? m.years),
    );
  }
  await c.logout();
}
/** Like the page: asks again until the reading is finished. */
async function read(): Promise<SubscriptionsResponse> {
  for (let i = 0; i < 40; i++) {
    const r = (await api<SubscriptionsResponse>('GET', '/api/subscriptions')).json;
    if (!r.mailboxes.some((m) => m.scanning)) return r;
    await new Promise((f) => setTimeout(f, 50));
  }
  throw new Error('la lettura non finisce');
}
const find = (r: SubscriptionsResponse, address: string, mailbox = ONE): SubscriptionSender | undefined =>
  r.senders.find((s) => s.address === address && s.accountId === id[mailbox]);
const incoming = async (mailbox: string) =>
  (await api<ListResponse>('GET', `/api/messages?accountId=${id[mailbox]}&folder=INBOX&limit=200`)).json.messages;

beforeAll(async () => {
  ctx = new Engine();
  await ctx.startUp();
  cookie = await ctx.enter('iscritta');
  await put(ONE, [
    {
      from: 'Negozio <News@negozio.example>',
      day: 1,
      h: `List-Unsubscribe: <https://negozio.example/vecchio>\r\n${ONE_CLICK}`,
    },
    {
      from: 'Negozio <news@negozio.example>',
      day: 5,
      h: `List-Unsubscribe: <https://negozio.example/nuovo>\r\n${ONE_CLICK}`,
    },
    {
      from: 'Giornale <giornale@stampa.example>',
      day: 7,
      h: 'List-Unsubscribe: <mailto:via@stampa.example?subject=via>\r\n',
    },
    { from: 'Giornale <giornale@stampa.example>', day: 8 },
    { from: 'newsletter@muta.example', day: 9 },
    {
      from: 'Finto <finto@banca.example>',
      day: 10,
      h: `Authentication-Results: mx.example.com; dmarc=fail header.from=banca.example\r\nList-Unsubscribe: <https://banca.example/via>\r\n${ONE_CLICK}`,
    },
    { from: 'Anna <anna@example.com>', day: 11 },
    {
      from: 'Domini <updates@m.domini.example>',
      day: 13,
      h: `List-Unsubscribe: <https://domini.example/via>\r\nList-Id: <1.domini.example>\r\nPrecedence: bulk\r\n${ONE_CLICK}`,
    },
    {
      from: 'Conto <help@acct.negozio.example>',
      day: 12,
      h: `List-Unsubscribe: <https://negozio.example/conto>\r\n${ONE_CLICK}`,
    },
  ]);
  await put(TWO, [
    { from: 'Vecchia <news@vecchia.example>', day: 1, years: 6 },
    { from: 'Copiata <news@copiata.example>', day: 1, years: 6, copiedOne: 0 },
    { from: 'Fedele <news@fedele.example>', day: 1, years: 6 },
    { from: 'Fedele <news@fedele.example>', day: 3 },
    {
      from: 'Negozio <news@negozio.example>',
      day: 2,
      h: `List-Unsubscribe: <https://negozio.example/due>\r\n${ONE_CLICK}`,
    },
  ]);
  for (const e of [ONE, TWO]) {
    const r = await api<AccountView>('POST', '/api/accounts', {
      name: e,
      email: e,
      displayName: e,
      color: '#3b82f6',
      appendSent: true,
      imap: { host: gm.host, port: gm.imapPort, tls: 'none', user: e, password: 'x' },
      smtp: { host: gm.host, port: gm.smtpPort, tls: 'none', user: e, password: 'x' },
    });
    expect(r.status, JSON.stringify(r.json)).toBeLessThan(300);
    id[e] = r.json.id;
  }
});
afterAll(() => ctx.close());

describe('iscrizioni', () => {
  it("elenca i mittenti di liste di tutte le caselle, con quante mail e l'ultima", async () => {
    const r = await read();
    expect(r.mailboxes).toHaveLength(2);
    for (const m of r.mailboxes)
      expect(m).toMatchObject({ complete: true, limited: false, error: null, scanned: m.total });
    expect(find(r, 'news@negozio.example')).toMatchObject({
      name: 'Negozio',
      count: 2,
      last: dateOn(5).toISOString(),
      unsubscribe: { kind: 'clic', host: 'negozio.example' },
      unsubscribedAt: null,
    });
    expect(find(r, 'news@negozio.example', TWO)).toMatchObject({ count: 1 });
    expect(find(r, 'giornale@stampa.example')).toMatchObject({
      count: 1,
      unsubscribe: { kind: 'mail', mailto: 'mailto:via@stampa.example?subject=via' },
    });
    expect(find(r, 'newsletter@muta.example')).toMatchObject({ count: 1, unsubscribe: null, message: null });
    expect(find(r, 'finto@banca.example')?.unsubscribe ?? null).toBeNull();
    expect(find(r, 'anna@example.com')).toBeUndefined();
    expect(r.senders[0]).toMatchObject({ address: 'news@negozio.example', accountId: id[ONE] });
    // The page doesn't need the address the server would write to.
    expect(JSON.stringify(r)).not.toContain('negozio.example/nuovo');
  });
  it("guarda solo gli ultimi tre mesi: chi non scrive da allora non c'è, e le mail vecchie non si contano", async () => {
    const r = await read();
    expect(find(r, 'news@vecchia.example', TWO)).toBeUndefined();
    // Copied here recently, but written years ago.
    expect(find(r, 'news@copiata.example', TWO)).toBeUndefined();
    expect(find(r, 'news@fedele.example', TWO)).toMatchObject({ count: 1, last: dateOn(3).toISOString() });
  });
  it('la posta sul proprio account non è una newsletter, anche se dice come disiscriversi', async () => {
    expect(find(await read(), 'help@acct.negozio.example')).toBeUndefined();
    const view = async (address: string) => {
      const m = (await incoming(ONE)).find((x) => x.from[0]!.address === address)!;
      const d = await api<MessageDetail>(
        'GET',
        `/api/message?accountId=${m.accountId}&folder=INBOX&uid=${m.uid}&uidValidity=${m.uidValidity}`,
      );
      expect(d.status).toBe(200);
      return { category: m.category, unsubscribe: d.json.unsubscribe?.kind };
    };
    expect(await view('help@acct.negozio.example')).toEqual({ category: 'notification', unsubscribe: undefined });
    expect(await view('updates@m.domini.example')).toEqual({ category: 'notification', unsubscribe: undefined });
    expect(find(await read(), 'updates@m.domini.example')).toBeUndefined();
    expect(await view('news@negozio.example')).toEqual({ category: 'newsletter', unsubscribe: 'clic' });
  });
  it("l'ultima parola sul mittente è di chi legge, in tutte e due le direzioni", async () => {
    const put = async (address: string, category: string | null) =>
      expect((await api('POST', '/api/categories', { address, category })).status).toBe(200);
    await put('giornale@stampa.example', 'notification');
    await put('updates@m.domini.example', 'newsletter');
    const r = await read();
    expect(find(r, 'giornale@stampa.example')).toBeUndefined();
    expect(find(r, 'updates@m.domini.example')).toMatchObject({ count: 1, unsubscribe: { kind: 'clic' } });
    // What is no longer a list isn't thrown away with the lists either.
    expect(
      (
        await api<{ moved: number }>('POST', '/api/subscriptions/trash', {
          accountId: id[ONE],
          address: 'giornale@stampa.example',
        })
      ).json.moved ?? 0,
    ).toBe(0);
    await put('giornale@stampa.example', null);
    await put('updates@m.domini.example', null);
    expect(find(await read(), 'giornale@stampa.example')).toMatchObject({ count: 1 });
  });
  it("disiscrive con il messaggio più recente e lo toglie dall'elenco, solo per quella casella", async () => {
    const s = find(await read(), 'news@negozio.example')!;
    expect((await api('POST', '/api/message/unsubscribe', s.message)).status).toBe(200);
    expect(ctx.unsubscriptions.map((d) => d.url)).toEqual(['https://negozio.example/nuovo']);
    const r = await read();
    expect(find(r, 'news@negozio.example')).toBeUndefined();
    expect(find(r, 'news@negozio.example', TWO)!.unsubscribedAt).toBeNull();
  });
  it("se scrive ancora dopo qualche giorno torna nell'elenco, con la data della richiesta", async () => {
    // Someone has the page open: the server watches the mailboxes.
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    // Mail dates have no milliseconds: the next second is surely after the request.
    await new Promise((f) => setTimeout(f, 1500));
    // What was already leaving doesn't bring it back.
    await put(ONE, [
      { from: 'Negozio <news@negozio.example>', day: 0, between: 0 },
      { from: 'Spia <spia@liste.example>', day: 0, between: 0, h: 'List-Unsubscribe: <https://liste.example/via>\r\n' },
    ]);
    await vi.waitFor(async () => expect(find(await read(), 'spia@liste.example')).toBeDefined(), {
      timeout: 20_000,
      interval: 500,
    });
    expect(find(await read(), 'news@negozio.example')).toBeUndefined();
    await put(ONE, [
      {
        from: 'Negozio <news@negozio.example>',
        day: 0,
        between: 4,
        h: `List-Unsubscribe: <https://negozio.example/ancora>\r\n${ONE_CLICK}`,
      },
    ]);
    const s = await vi.waitFor(
      async () => {
        const x = find(await read(), 'news@negozio.example');
        expect(x).toBeDefined();
        return x!;
      },
      { timeout: 20_000, interval: 500 },
    );
    ws.close();
    expect(s).toMatchObject({ count: 4, unsubscribe: { kind: 'clic' } });
    expect(Date.now() - Date.parse(s.unsubscribedAt!)).toBeLessThan(120_000);
  }, 60_000);
  it('sposta nel cestino solo la posta di lista di quel mittente, e si annulla', async () => {
    const before = (await incoming(ONE)).length;
    const r = await api<{ undo: UndoInfo[]; moved: number; remaining: number }>('POST', '/api/subscriptions/trash', {
      accountId: id[ONE],
      address: 'giornale@stampa.example',
    });
    expect(r.json).toMatchObject({ moved: 1, remaining: 0 });
    let rest = await incoming(ONE);
    expect(rest).toHaveLength(before - 1);
    // Their other mail, without list headers, is still there.
    expect(rest.filter((m) => m.from[0]!.address === 'giornale@stampa.example')).toHaveLength(1);
    expect(find(await read(), 'giornale@stampa.example')).toBeUndefined();
    for (const u of r.json.undo) {
      const a = await api('POST', '/api/messages/actions', {
        messages: u.uids.map((uid) => ({ accountId: u.accountId, folder: u.folder, uid, uidValidity: u.uidValidity })),
        action: { type: 'move', destination: u.restoreTo },
      });
      expect(a.status).toBe(200);
    }
    rest = await incoming(ONE);
    expect(rest).toHaveLength(before);
    // Back in the inbox: it reappears right away, without waiting.
    expect(find(await read(), 'giornale@stampa.example')).toMatchObject({ count: 1 });
  });
  it('la disiscrizione che parte per mail toglie il mittente come quella con un clic, e le sue mail restano', async () => {
    const sendMail = async (to: string, subject: string) => {
      const form = new FormData();
      form.set(
        'payload',
        JSON.stringify({
          accountId: id[ONE],
          to,
          cc: '',
          bcc: '',
          subject,
          html: '<p>via</p>',
          inReplyTo: null,
          references: [],
          forwardFrom: null,
          replaceDraft: null,
          answering: null,
          undoSeconds: 0,
        }),
      );
      const q = new Response(form);
      const res = await ctx.inject({
        method: 'POST',
        url: '/api/send',
        headers: { cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
        payload: Buffer.from(await q.arrayBuffer()),
      });
      expect(res.statusCode, res.body).toBe(200);
    };
    const howMany = async () =>
      (await incoming(ONE)).filter((m) => m.from[0]!.address === 'giornale@stampa.example').length;
    const before = await howMany();
    await sendMail('via@stampa.example', 'Una domanda');
    expect(find(await read(), 'giornale@stampa.example')).toBeDefined();
    await sendMail('via@stampa.example', 'via');
    expect(find(await read(), 'giornale@stampa.example')).toBeUndefined();
    expect(await howMany()).toBe(before);
  });
  it('un altro utente non vede né tocca queste caselle', async () => {
    const other = await ctx.enter('estranea');
    expect((await api<SubscriptionsResponse>('GET', '/api/subscriptions', undefined, other)).json).toEqual({
      senders: [],
      mailboxes: [],
    });
    expect(
      (await api('POST', '/api/subscriptions/trash', { accountId: id[ONE], address: 'news@negozio.example' }, other))
        .status,
    ).toBe(404);
  });
  it('prima di aver letto tutta la casella non butta niente', async () => {
    await ctx.stop();
    await ctx.startUp();
    const r = await api<{ error: string }>('POST', '/api/subscriptions/trash', {
      accountId: id[ONE],
      address: 'news@negozio.example',
    });
    expect(r.status).toBe(400);
    expect(r.json.error).toContain('ancora leggendo');
  });
  it('le caselle si leggono da sole, senza aprire la pagina, che poi risponde subito', async () => {
    // Throwing away doesn't start a reading: it only works once the background one has finished.
    const ready = async (e: string) =>
      (await api('POST', '/api/subscriptions/trash', { accountId: id[e], address: 'nessuno@example.com' })).status ===
      200;
    const until = Date.now() + 40_000;
    while (!((await ready(ONE)) && (await ready(TWO)))) {
      if (Date.now() > until) throw new Error('nessuno ha letto le caselle');
      await new Promise((f) => setTimeout(f, 500));
    }
    const r = (await api<SubscriptionsResponse>('GET', '/api/subscriptions')).json;
    expect(r.mailboxes.map((m) => [m.complete, m.scanning])).toEqual([
      [true, false],
      [true, false],
    ]);
    expect(find(r, 'news@negozio.example')).toMatchObject({ count: 4 });
  }, 60_000);
});
