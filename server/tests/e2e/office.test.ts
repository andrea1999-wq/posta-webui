import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, Office, OfficeClicks, OfficeSignature } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Signatures for everybody: who may decide them, and what really arrives. */
const gm = inject('greenmail');
const PW = 'cavallo batteria graffetta';
const [ANNA, BRUNO, PRIVATE] = ['anna@ufficio.example', 'bruno@fuori.example', 'anna@casa.example'];
let ctx: Engine;
let owner = '';
let other = '';
const boxes: Record<string, string> = {};
const NONE = {
  on: true,
  design: null,
  place: 'instead',
  senders: ['@ufficio.example'],
  except: [],
  towards: 'all',
  kind: 'all',
  from: null,
  until: null,
  clicks: false,
};

async function api<T = Record<string, unknown>>(
  method: string,
  url: string,
  body?: unknown,
  cookie = owner,
): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: r.body ? (JSON.parse(r.body) as T) : (null as T) };
}
async function enter(username: string, code: string) {
  const r = await ctx.inject({
    method: 'POST',
    url: '/auth/password/register',
    headers: { 'x-posta': '1', 'content-type': 'application/json' },
    payload: JSON.stringify({ username, password: PW, code }),
  });
  expect(r.statusCode, r.body).toBe(200);
  return r.cookies[0]!.split(';')[0]!;
}
async function send(from: string, subject: string, html: string, to = BRUNO, extra: object = {}) {
  const f = new FormData();
  f.append(
    'payload',
    JSON.stringify({
      accountId: boxes[from],
      to,
      cc: '',
      bcc: '',
      subject,
      html,
      inReplyTo: null,
      references: [],
      forwardFrom: null,
      replaceDraft: null,
      answering: null,
      ...extra,
    }),
  );
  const q = new Request('http://x/', { method: 'POST', body: f });
  const r = await ctx.inject({
    method: 'POST',
    url: '/api/send',
    headers: { cookie: owner, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
    payload: Buffer.from(await q.arrayBuffer()),
  });
  expect(r.statusCode, r.body).toBe(200);
}
/** What arrived, on one line and without quoted-printable. */
async function arrived(subject: string, user = BRUNO): Promise<string> {
  let found = '';
  await expect
    .poll(
      async () => {
        const c = new ImapFlow({
          host: gm.host,
          port: gm.imapPort,
          secure: false,
          doSTARTTLS: false,
          auth: { user, pass: 'x' },
          logger: false,
        });
        c.on('error', () => {});
        await c.connect();
        await c.mailboxOpen('INBOX');
        const l = await c.fetchAll('1:*', { source: true, envelope: true }).catch(() => []);
        await c.logout();
        const m = l.find((x) => x.envelope!.subject === subject);
        if (m) found = m.source!.toString();
        return !!m;
      },
      { timeout: 20_000 },
    )
    .toBe(true);
  return found.replace(/=\r\n/g, '').replace(/=([0-9A-F]{2})/g, (_, h: string) => String.fromCharCode(parseInt(h, 16)));
}

beforeAll(async () => {
  ctx = new Engine({ POSTA_DEVELOPMENT: '0', POSTA_REGISTRATION: 'first' });
  await ctx.startUp();
  owner = await enter('titolare', /primo utente: (\S+)/.exec(ctx.journal)![1]!);
  for (const email of [ANNA, PRIVATE]) {
    const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: email, password: 'x' });
    const r = await api<AccountView>('POST', '/api/accounts', {
      name: email,
      displayName: 'Anna Rossi',
      email,
      color: '#112233',
      imap: s(gm.imapPort),
      smtp: s(gm.smtpPort),
      appendSent: false,
    });
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    boxes[email] = r.json.id;
  }
});
afterAll(() => ctx?.close());

describe('firme per tutti', () => {
  it('le decide solo chi gestisce il server', async () => {
    const i = await api<{ url: string }>('POST', '/api/users/invites', { note: '' });
    const code = /invito=([\w-]{43})/.exec(JSON.stringify(i.json))![1]!;
    const r = await ctx.inject({
      method: 'POST',
      url: '/auth/invite/accept',
      headers: { 'x-posta': '1', 'content-type': 'application/json' },
      payload: JSON.stringify({ code, username: 'ospite', password: PW }),
    });
    expect(r.statusCode, r.body).toBe(200);
    other = r.cookies[0]!.split(';')[0]!;
    for (const [m, u, b] of [
      ['GET', '/api/office'],
      ['POST', '/api/office/signatures', { ...NONE, name: 'x', html: 'x' }],
      ['PUT', '/api/office/people', { people: {} }],
      ['PUT', '/api/office/order', { ids: [] }],
      ['POST', '/api/office/preview', { html: 'x', email: ANNA }],
      ['DELETE', '/api/office/signatures/x'],
    ] as [string, string, unknown?][])
      expect((await api(m, u, b, other)).status, `${m} ${u}`).toBe(403);
    // Someone else's mailbox isn't even confirmed.
    expect((await api('GET', `/api/office/mine?accountId=${boxes[ANNA]}`, undefined, other)).status).toBe(404);
  });
  it('dati sbagliati o pericolosi non entrano', async () => {
    const bad = async (x: object) =>
      (await api('POST', '/api/office/signatures', { ...NONE, name: 'x', html: 'x', ...x })).status;
    expect([
      await bad({ senders: [] }),
      await bad({ senders: ['ufficio'] }),
      await bad({ html: '{{password}}' }),
      await bad({ from: '2026-12-31', until: '2026-12-01' }),
      await bad({ name: ' ' }),
    ]).toEqual([400, 400, 400, 400, 400]);
    const r = await api<OfficeSignature>('POST', '/api/office/signatures', {
      ...NONE,
      on: false,
      name: 'x',
      html: '<b onclick="x()">A</b><script>x()</script>',
    });
    expect(r.json.html).toBe('<b>A</b>');
    expect((await api('DELETE', `/api/office/signatures/${r.json.id}`)).status).toBe(200);
    expect((await api('DELETE', `/api/office/signatures/${r.json.id}`)).status).toBe(404);
  });
  it('arrivano con i dati di chi scrive, al posto della sua e sopra la citazione', async () => {
    expect(
      (
        await api('PUT', '/api/office/people', {
          people: { [ANNA.toUpperCase()]: { role: 'Direttrice <x>', phone: ' ' } },
        })
      ).status,
    ).toBe(200);
    expect(
      (
        await api('POST', '/api/office/signatures', {
          ...NONE,
          name: 'Ufficio',
          html: '<div>{{nome}}<br>{{ruolo}}<br>Tel. {{telefono}}</div>',
        })
      ).status,
    ).toBe(200);
    expect(
      (
        await api('POST', '/api/office/signatures', {
          ...NONE,
          name: 'Fiera',
          place: 'below',
          towards: 'outside',
          html: '<p>Vieni alla fiera</p>',
        })
      ).status,
    ).toBe(200);
    expect(
      (
        await api('POST', '/api/office/signatures', {
          ...NONE,
          name: 'Spenta',
          on: false,
          place: 'below',
          html: '<p>Non si vede</p>',
        })
      ).status,
    ).toBe(200);
    expect((await api('GET', `/api/office/mine?accountId=${boxes[ANNA]}`)).json).toEqual({
      instead: ['Ufficio'],
      below: ['Fiera'],
    });
    expect((await api('GET', `/api/office/mine?accountId=${boxes[PRIVATE]}`)).json).toEqual({ instead: [], below: [] });
    await send(
      ANNA,
      'Con firma',
      '<p>Ciao</p><div class="posta-firma"><div>-- </div><div>La mia firma</div></div><p>Il 3 Bruno ha scritto:</p><blockquote type="cite"><p>Domanda</p></blockquote>',
      BRUNO,
      { inReplyTo: '<uno@fuori.example>' },
    );
    const t = await arrived('Con firma');
    expect(t).toContain('Direttrice &lt;x&gt;');
    expect(t).toContain('Anna Rossi');
    expect(t).not.toMatch(/La mia firma|Tel\.|Non si vede|\{\{/);
    const at = (s: string) => t.lastIndexOf(s);
    expect(at('Ciao')).toBeLessThan(at('Direttrice'));
    expect(at('Direttrice')).toBeLessThan(at('Vieni alla fiera'));
    expect(at('Vieni alla fiera')).toBeLessThan(at('Domanda'));
    // The plain text says the same.
    expect(t.match(/Vieni alla fiera/g)).toHaveLength(2);
  });
  it('una casella privata sullo stesso server non viene toccata; ai colleghi niente avvisi', async () => {
    await send(PRIVATE, 'Privato', '<p>Ciao</p><div class="posta-firma"><div>Anna</div></div>');
    expect(await arrived('Privato')).not.toMatch(/Direttrice|fiera/);
    await send(ANNA, 'Interno', '<p>Ciao</p>', 'carla@ufficio.example');
    const t = await arrived('Interno', 'carla@ufficio.example');
    expect(t).toContain('Direttrice');
    expect(t).not.toContain('fiera');
  });
  it('fra quelle che sostituiscono vale la prima, e l’ordine si cambia', async () => {
    const more = (
      await api<OfficeSignature>('POST', '/api/office/signatures', {
        ...NONE,
        name: 'Nuova',
        html: '<p>Firma nuova</p>',
      })
    ).json;
    const l = (await api<Office>('GET', '/api/office')).json.signatures;
    expect(l.map((s) => s.name)).toEqual(['Ufficio', 'Fiera', 'Spenta', 'Nuova']);
    expect((await api('PUT', '/api/office/order', { ids: [more.id, ...l.map((s) => s.id)] })).status).toBe(200);
    await send(ANNA, 'Ordine', '<p>Ciao</p>');
    const t = await arrived('Ordine');
    expect(t).toContain('Firma nuova');
    expect(t).not.toContain('Direttrice');
  });
  it('i link contati portano alla pagina e si sommano, senza dire chi', async () => {
    const s = (
      await api<OfficeSignature>('POST', '/api/office/signatures', {
        ...NONE,
        name: 'Contata',
        place: 'below',
        clicks: true,
        html: '<p><a href="https://example.com/offerta?a=1&amp;b=2">Offerta</a> <a href="mailto:x@example.com">Scrivi</a></p>',
      })
    ).json;
    await send(ANNA, 'Con i clic', '<p>Ciao</p>');
    const t = await arrived('Con i clic');
    const path = /https?:\/\/[^/"]+(\/c\/[\w-]{22})"/.exec(t)![1]!;
    expect(t).toContain('mailto:x@example.com');
    const follow = (ua: string, url = path) =>
      ctx.inject({ method: 'GET', url, headers: { 'user-agent': ua, 'sec-fetch-site': 'cross-site' } });
    const person = 'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0';
    const r = await follow(person);
    expect([r.statusCode, r.headers.location]).toEqual([302, 'https://example.com/offerta?a=1&b=2']);
    await follow('curl/8.0');
    expect((await follow(person, '/c/aaaaaaaaaaaaaaaaaaaaaa')).statusCode).toBe(404);
    const c = (await api<OfficeClicks>('GET', '/api/office/clicks')).json.signatures;
    expect(c).toMatchObject([
      {
        id: s.id,
        name: 'Contata',
        counting: true,
        sent: 1,
        links: [{ url: 'https://example.com/offerta?a=1&b=2', total: 1, recent: 1 }],
        days: [{ clicks: 1 }],
      },
    ]);
    expect((await api('GET', '/api/office/clicks', undefined, other)).status).toBe(403);
  });
  it('l’anteprima è quella che arriva', async () => {
    const r = await api<{ html: string }>('POST', '/api/office/preview', {
      html: '<p>{{role}}</p><p>{{mobile}}</p>',
      email: ANNA,
    });
    expect(r.json.html).toContain('Direttrice &lt;x&gt;');
    expect(r.json.html).not.toContain('{{');
  });
});
