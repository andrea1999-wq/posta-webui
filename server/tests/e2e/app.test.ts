import crypto from 'node:crypto';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, DiscoveredServers } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** What the PC and Android apps need: the alert channel and the server search. */
const gm = inject('greenmail');
const DORA = 'dora@example.com';
const XML = `<clientConfig version="1.1"><emailProvider id="x"><incomingServer type="imap"><hostname>imap.nota.it</hostname><port>993</port><socketType>SSL</socketType><username>%EMAILADDRESS%</username></incomingServer><outgoingServer type="smtp"><hostname>smtp.nota.it</hostname><port>465</port><socketType>SSL</socketType><username>%EMAILLOCALPART%</username></outgoingServer></emailProvider></clientConfig>`;

type NoticeBar = {
  id: number;
  data: { title?: string; body?: string; tag?: string; url?: string; type?: string; tags?: string[] };
};
let ctx: Engine;
let cookie = '';
let account: AccountView;
let archive: http.Server;
const requests: string[] = [];

const imap = async <T>(fn: (c: ImapFlow) => Promise<T>) => {
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: DORA, pass: 'x' },
    logger: false,
  });
  c.on('error', () => {});
  await c.connect();
  try {
    return await fn(c);
  } finally {
    await c.logout();
  }
};
const arrives = (subject: string) =>
  imap((c) =>
    c.append(
      'INBOX',
      Buffer.from(
        `From: Bruno <bruno@example.com>\r\nTo: ${DORA}\r\nSubject: ${subject}\r\nDate: ${new Date().toUTCString()}\r\nMessage-ID: <${crypto.randomUUID()}@example.com>\r\n\r\nciao\r\n`,
      ),
    ),
  );
const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const waitUntil = async (fn: () => boolean, ms = 20_000) => {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((r) => setTimeout(r, 100)))
    if (fn()) return true;
  return false;
};

/** Connects as the app does and collects the alerts. */
async function app(from?: number, c = cookie, headers: Record<string, string> = { 'x-posta': '1' }) {
  const stop = new AbortController();
  const r = await fetch(
    `${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications${from === undefined ? '' : `?da=${from}`}`,
    { headers: { cookie: c, ...headers }, signal: stop.signal },
  );
  const s = {
    status: r.status,
    kind: r.headers.get('content-type') ?? '',
    notices: [] as NoticeBar[],
    ready: 0,
    finished: false,
    close: () => stop.abort(),
  };
  void (async () => {
    let rest = '';
    try {
      for await (const p of r.body!.pipeThrough(new TextDecoderStream())) {
        rest += p;
        for (let i; (i = rest.indexOf('\n\n')) >= 0; rest = rest.slice(i + 2)) {
          const rows = Object.fromEntries(
            rest
              .slice(0, i)
              .split('\n')
              .map((x) => [x.slice(0, x.indexOf(':')), x.slice(x.indexOf(':') + 1).trim()]),
          );
          if (rows.event === 'pronto') s.ready = Number(rows.data);
          if (rows.event === 'avviso') s.notices.push(JSON.parse(rows.data!) as NoticeBar);
        }
      }
    } catch {
      /* closed by us */
    }
    s.finished = true;
  })();
  return s;
}
const marker = () => ctx.rows('SELECT * FROM inbox_state WHERE account_id = ?', account.id).length > 0;

beforeAll(async () => {
  archive = http.createServer((req, res) => {
    const u = new URL(req.url!, 'http://x').searchParams.get('url')!;
    requests.push(u);
    const x =
      u === 'https://autoconfig.thunderbird.net/v1.1/nota.it'
        ? XML
        : u === 'https://autoconfig.gira.it/mail/config-v1.1.xml'
          ? 'gira'
          : u.includes('enorme.it')
            ? 'x'.repeat(2_000_000)
            : null;
    if (x === 'gira') res.writeHead(302, { location: 'http://192.168.1.1/x' }).end();
    else res.writeHead(x ? 200 : 404).end(x ?? '');
  });
  await new Promise<void>((ok) => archive.listen(0, '127.0.0.1', ok));
  ctx = new Engine({ POSTA_PROVA_RICERCA: `http://127.0.0.1:${(archive.address() as AddressInfo).port}/` });
  await ctx.startUp();
  cookie = await ctx.enter();
  await api('PUT', '/api/preferences', { notificationContent: 'full' });
  await arrives('Vecchio, già in casella');
  const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: DORA, password: 'pw' });
  account = (
    await api('POST', '/api/accounts', {
      name: 'Dora',
      displayName: 'Dora',
      email: DORA,
      color: '#123456',
      imap: server(gm.imapPort),
      smtp: server(gm.smtpPort),
      appendSent: false,
    })
  ).json;
});
afterAll(async () => {
  await ctx?.close();
  archive?.close();
});

describe('avvisi per le app', () => {
  it("chiede l'accesso e l'intestazione che un altro sito non può mandare", async () => {
    expect((await app(undefined, '')).status).toBe(401);
    expect((await app(undefined, cookie, {})).status).toBe(403);
  });

  it("avvisa della posta nuova, non di quella vecchia, e chiude l'avviso quando la si legge", async () => {
    const a = await app();
    expect([a.status, a.kind]).toEqual([200, 'text/event-stream']);
    expect(await waitUntil(marker)).toBe(true);
    await arrives('Primo avviso');
    expect(await waitUntil(() => a.notices.length > 0)).toBe(true);
    expect(a.notices[0]!.data).toMatchObject({ title: 'Bruno', body: 'Primo avviso' });
    expect(a.notices[0]!.data.url).toMatch(/^\/\?open=/);
    const [uidValidity, uid] = a.notices[0]!.data.url!.split('.').slice(1);
    await api('POST', '/api/messages/actions', {
      messages: [{ accountId: account.id, folder: 'INBOX', uid: Number(uid), uidValidity }],
      action: { type: 'seen', value: true },
    });
    expect(
      await waitUntil(
        () => a.notices.some((x) => x.data.type === 'clear' && x.data.tags!.includes(a.notices[0]!.data.tag!)),
        50_000,
      ),
    ).toBe(true);
    a.close();
  });

  it("chi torna dopo un'interruzione riceve ciò che ha perso, una volta sola", async () => {
    const [a, b] = [await app(), await app()];
    await arrives('Visto da entrambi');
    expect(await waitUntil(() => a.notices.length > 0 && b.notices.length > 0)).toBe(true);
    const last = b.notices.at(-1)!.id;
    b.close();
    await arrives('Perso da uno');
    expect(await waitUntil(() => a.notices.some((x) => x.data.body === 'Perso da uno'))).toBe(true);
    const c = await app(last);
    expect(await waitUntil(() => c.notices.length > 0)).toBe(true);
    await new Promise((r) => setTimeout(r, 1500));
    expect(c.notices.filter((x) => x.data.type !== 'clear').map((x) => x.data.body)).toEqual(['Perso da uno']);
    a.close();
    c.close();
  });

  it('avvisa il telefono anche con la pagina aperta davanti sul computer', async () => {
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie, origin: ctx.base } });
    ws.send(JSON.stringify({ type: 'presence', active: true }));
    await new Promise((r) => setTimeout(r, 300));
    const a = await app();
    await arrives('Con il sito aperto');
    expect(await waitUntil(() => a.notices.some((x) => x.data.body?.includes('Con il sito aperto')))).toBe(true);
    a.close();
    ws.close();
  });

  it('annuncia anche ciò che è arrivato mentre nessuna app era collegata', async () => {
    const a = await app();
    expect(await waitUntil(marker)).toBe(true);
    a.close();
    // Watching stops by itself after twenty seconds without anyone.
    await new Promise((r) => setTimeout(r, 22_000));
    await arrives('Arrivato nel silenzio');
    const b = await app(Date.now() - 60_000);
    expect(await waitUntil(() => b.notices.some((x) => x.data.body === 'Arrivato nel silenzio'))).toBe(true);
    b.close();
  });

  it('non passa niente a un altro utente e si chiude con la sessione', async () => {
    const other = await ctx.enter('estraneo');
    const [owner, stranger] = [await app(), await app(undefined, other)];
    await arrives('Solo per Dora');
    expect(await waitUntil(() => owner.notices.length > 0)).toBe(true);
    expect(stranger.notices).toEqual([]);
    await api('POST', '/auth/logout', {}, other);
    expect(await waitUntil(() => stranger.finished)).toBe(true);
    expect((await app(undefined, other)).status).toBe(401);
    owner.close();
  });

  it("un utente non può aprire canali all'infinito", async () => {
    const plenty = await ctx.enter('tanti');
    const l = await Promise.all(Array.from({ length: 25 }, () => app(undefined, plenty)));
    expect(l.filter((x) => x.status === 200)).toHaveLength(20);
    expect(l.filter((x) => x.status === 429)).toHaveLength(5);
    l.forEach((x) => x.close());
  });
});

describe('ricerca dei server', () => {
  const search = (email: string) => api('POST', '/api/accounts/discover', { email });
  it("trova i server e non rivela l'indirizzo a nessuno", async () => {
    requests.length = 0;
    const { status, json } = (await search('Anna@Nota.it')) as { status: number; json: { found: DiscoveredServers } };
    expect(status).toBe(200);
    expect(json.found).toEqual({
      imap: { host: 'imap.nota.it', port: 993, tls: 'tls', user: 'Anna@Nota.it' },
      smtp: { host: 'smtp.nota.it', port: 465, tls: 'tls', user: 'Anna' },
      source: 'thunderbird',
      check: false,
      oauthOnly: false,
    });
    expect(requests.length).toBeGreaterThan(0);
    expect(requests.join().toLowerCase()).not.toContain('anna');
  });
  it('quando non trova nulla lo dice, senza errori', async () => {
    for (const e of ['a@ignota.it', 'a@gira.it', 'a@enorme.it'])
      expect((await search(e)).json).toEqual({ found: null });
    expect(requests.some((u) => u.includes('192.168'))).toBe(false);
  });
  it('rifiuta indirizzi interni o rotti e chi esagera', async () => {
    for (const e of ['anna', 'a@127.0.0.1', 'a@[::1]', 'a@x.it/../y']) expect((await search(e)).status, e).toBe(400);
    const states = await Promise.all(Array.from({ length: 45 }, () => search('a@ignota.it').then((r) => r.status)));
    expect(states).toContain(429);
  });
});
