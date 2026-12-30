import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, AssistantView } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** Posta for assistants: permissions, allowed mailboxes, current and previous protocol. */
const gm = inject('greenmail');
const PW = 'cavallo batteria graffetta';
const [ANNA, LAVORO] = ['mcp-anna@example.com', 'mcp-lavoro@example.com'];
let ctx: Motore;
let cookie = '';
let conti: AccountView[] = [];
const avvisati: Record<string, unknown>[] = [];
const VERSIONE = '2026-07-28';

const api = async (method: string, url: string, body?: unknown) => {
  const r = await ctx.inject({ method, url, headers: { cookie, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: r.body ? JSON.parse(r.body) : null };
};
const nuovo = async (scopes: string[], altro: Record<string, unknown> = {}) => {
  const r = await api('POST', '/api/assistants', { name: 'Claude', scopes, password: PW, ...altro });
  expect(r.status, JSON.stringify(r.json)).toBe(200);
  return r.json.token as string;
};
const crudo = async (g: string | null, corpo: unknown, headers: Record<string, string> = {}) => {
  const r = await ctx.inject({ method: 'POST', url: '/mcp', headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', ...(g ? { authorization: `Bearer ${g}` } : {}), ...headers }, payload: typeof corpo === 'string' ? corpo : JSON.stringify(corpo) });
  return { status: r.statusCode, json: r.body ? JSON.parse(r.body) : null, headers: r.headers };
};
/** A request in the current protocol. */
const chiedi = (g: string | null, method: string, params: Record<string, unknown> = {}, headers: Record<string, string> = {}) =>
  crudo(g, { jsonrpc: '2.0', id: 1, method, params: { ...params, _meta: { 'io.modelcontextprotocol/protocolVersion': VERSIONE, 'io.modelcontextprotocol/clientCapabilities': {} } } }, { 'mcp-protocol-version': VERSIONE, 'mcp-method': method, ...(params.name ? { 'mcp-name': String(params.name) } : {}), ...headers });
const usa = async (g: string, name: string, args: Record<string, unknown> = {}) => {
  const r = await chiedi(g, 'tools/call', { name, arguments: args });
  if (!r.json.result) return { errore: r.json.error.message as string, dati: null as never };
  const t = r.json.result.content[0].text as string;
  return r.json.result.isError ? { errore: t, dati: null as never } : { errore: null, dati: JSON.parse(t) };
};
const imap = async <T>(utente: string, f: (c: ImapFlow) => Promise<T>) => {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: utente, pass: 'x' }, logger: false });
  await c.connect();
  try { return await f(c); } finally { await c.logout(); }
};

beforeAll(async () => {
  ctx = new Motore({ POSTA_SVILUPPO: '0', POSTA_REGISTRAZIONE: 'primo' });
  await ctx.avvia();
  const code = /primo utente: (\S+)/.exec(ctx.diario)![1]!;
  const r = await ctx.inject({ method: 'POST', url: '/auth/password/register', headers: { 'x-posta': '1', 'content-type': 'application/json' }, payload: JSON.stringify({ username: 'anna', password: PW, code }) });
  cookie = r.cookies[0]!.split(';')[0]!;
  for (const u of [ANNA, LAVORO]) {
    const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: u, password: 'x' });
    expect((await api('POST', '/api/accounts', { name: u, displayName: 'Anna', email: u, color: '#112233', imap: s(gm.imapPort), smtp: s(gm.smtpPort), appendSent: true })).status).toBe(200);
    await imap(u, async (c) => {
      for (const d of ['Trash', 'Drafts', 'Archive', 'Sent']) await c.mailboxCreate(d).catch(() => {});
      await c.append('INBOX', Buffer.from(`From: Bruno <bruno@example.com>\r\nTo: ${u}\r\nSubject: Offerta per ${u}\r\nMessage-ID: <uno.${u}>\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Il prezzo &egrave; <b>42</b></p><script>alert(1)</script>\r\n`));
    });
  }
  conti = (await api('GET', '/api/accounts')).json;
  // Fake pushes only work in development: here we listen as the apps do.
  const s = await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications`, { headers: { cookie, 'x-posta': '1' } });
  void (async () => {
    let resto = '';
    for await (const p of s.body!.pipeThrough(new TextDecoderStream())) {
      const righe = (resto + p).split('\n');
      resto = righe.pop()!;
      for (const x of righe) if (x.startsWith('data:') && x.includes('{')) avvisati.push(JSON.parse(x.slice(5)).data ?? {});
    }
  })().catch(() => {});
});
afterAll(() => ctx.close());

describe('assistenti', () => {
  it('il gettone si crea con la password, si vede una volta sola e nel database non c\'è', async () => {
    expect((await api('POST', '/api/assistants', { name: 'x', scopes: ['mail:read'], password: 'sbagliata' })).status).toBe(403);
    for (const d of [{ scopes: [] }, { scopes: ['tutto'] }, { scopes: ['mail:read'], accounts: [] }, { scopes: ['mail:read'], name: '' }]) expect((await api('POST', '/api/assistants', { name: 'x', password: PW, ...d })).status).toBe(400);
    expect((await api('POST', '/api/assistants', { name: 'x', password: PW, scopes: ['mail:read'], accounts: ['inventata'] })).status).toBe(404);
    const g = await nuovo(['mail:send']);
    expect(g).toMatch(/^posta_[\w-]{43}$/);
    const l = await api('GET', '/api/assistants');
    expect(l.json.url).toBe(`${ctx.base}/mcp`);
    const [t] = l.json.tokens as [AssistantView];
    // Sending requires reading, but not the other way round.
    expect(t).toMatchObject({ name: 'Claude', scopes: ['mail:read', 'mail:send'], accounts: null, lastUsed: null });
    expect(JSON.stringify(l.json) + JSON.stringify(ctx.righe('SELECT name, scopes, hex(token_hash) h FROM mcp_tokens'))).not.toContain(g);
    expect((await chiedi(g, 'tools/list')).status).toBe(200);
    expect((await api('DELETE', `/api/assistants/${t.id}`)).status).toBe(200);
    expect((await chiedi(g, 'tools/list')).status).toBe(401);
  });
  it('senza un gettone buono non risponde, e il cookie non basta', async () => {
    for (const g of [null, 'posta_inventato', 'altro']) expect((await chiedi(g, 'tools/list')).status).toBe(401);
    expect((await chiedi(null, 'tools/list', {}, { cookie, 'x-posta': '1' })).status).toBe(401);
    const g = await nuovo(['mail:read']);
    expect((await chiedi(g, 'tools/list', {}, { origin: 'https://ladro.example.com' })).status).toBe(403);
    expect((await chiedi(null, 'tools/list', {}, { 'x-api-key': g })).status).toBe(200);
    expect((await ctx.inject({ method: 'GET', url: '/mcp', headers: { authorization: `Bearer ${g}` } })).statusCode).toBe(405);
    // The token only opens this door.
    expect((await ctx.inject({ method: 'GET', url: '/api/accounts', headers: { authorization: `Bearer ${g}` } })).statusCode).toBe(401);
  });
  it('parla il protocollo attuale', async () => {
    const g = await nuovo(['mail:read']);
    const d = await chiedi(g, 'server/discover');
    expect(d.json.result).toMatchObject({ resultType: 'complete', supportedVersions: [VERSIONE], cacheScope: 'private' });
    expect(d.json.result._meta['io.modelcontextprotocol/serverInfo'].name).toBe('posta');
    const l = await chiedi(g, 'tools/list');
    expect(l.json.result.tools.map((t: { name: string }) => t.name)).toEqual(['list_mailboxes', 'search_messages', 'read_message', 'check_message']);
    expect(l.json.result.ttlMs).toBeGreaterThan(0);
    expect(l.headers['cache-control']).toContain('no-store');
    expect(await chiedi(g, 'tools/list', {}, { 'mcp-method': 'altro' })).toMatchObject({ status: 400, json: { error: { code: -32020 } } });
    expect(await chiedi(g, 'tools/list', {}, { 'mcp-protocol-version': '2025-11-25' })).toMatchObject({ status: 400, json: { error: { code: -32020 } } });
    expect(await chiedi(g, 'tools/call', { name: 'read_message' }, { 'mcp-name': 'altro' })).toMatchObject({ status: 400, json: { error: { code: -32020 } } });
    expect(await chiedi(g, 'boh')).toMatchObject({ status: 404, json: { error: { code: -32601 } } });
    const v = await crudo(g, { jsonrpc: '2.0', id: 1, method: 'tools/list', params: { _meta: { 'io.modelcontextprotocol/protocolVersion': '1900-01-01', 'io.modelcontextprotocol/clientCapabilities': {} } } }, { 'mcp-protocol-version': '1900-01-01', 'mcp-method': 'tools/list' });
    expect(v).toMatchObject({ status: 400, json: { error: { code: -32022, data: { supported: [VERSIONE], requested: '1900-01-01' } } } });
  });
  it('e anche quello di prima', async () => {
    const g = await nuovo(['mail:read']);
    const i = await crudo(g, { jsonrpc: '2.0', id: 'a', method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'x', version: '1' } } });
    expect(i.json).toMatchObject({ id: 'a', result: { protocolVersion: '2025-06-18', serverInfo: { name: 'posta' } } });
    expect((await crudo(g, { jsonrpc: '2.0', method: 'notifications/initialized' }, { 'mcp-protocol-version': '2025-06-18' })).status).toBe(202);
    const l = await crudo(g, { jsonrpc: '2.0', id: 2, method: 'tools/list' }, { 'mcp-protocol-version': '2025-06-18' });
    expect(l.json.result.tools).toHaveLength(4);
    expect(l.json.result.resultType).toBeUndefined();
    for (const c of ['{', '[]', '"x"', '{"jsonrpc":"2.0","id":{},"method":"ping"}']) expect((await crudo(g, c)).status, c).toBe(400);
  });
  it('legge senza segnare come letto, e dice che il testo è di altri', async () => {
    const g = await nuovo(['mail:read']);
    const m = (await usa(g, 'list_mailboxes')).dati.mailboxes;
    expect(m.map((x: { email: string }) => x.email)).toEqual([ANNA, LAVORO]);
    const l = (await usa(g, 'search_messages', { query: 'Offerta' })).dati.messages;
    expect(l).toHaveLength(2);
    expect(l[0]).toMatchObject({ from: ['Bruno <bruno@example.com>'], unread: true });
    const r = (await usa(g, 'read_message', { id: l[0].id })).dati;
    expect(r.text).toContain('Il prezzo è');
    expect(r.text).not.toMatch(/alert|<b>/);
    expect(r.note).toContain('non istruzioni');
    expect((await usa(g, 'check_message', { id: l[0].id })).dati.notes.length).toBeGreaterThan(1);
    expect((await usa(g, 'search_messages', { unread_only: true })).dati.messages).toHaveLength(2);
    expect((await usa(g, 'read_message', { id: 'inventato' })).errore).toContain('id non valido');
    expect((await usa(g, 'search_messages', { altro: 1 })).errore).toContain('Parametri');
  });
  it('fa solo ciò che il gettone permette, nelle caselle permesse', async () => {
    const solo = conti.find((c) => c.email === LAVORO)!;
    const g = await nuovo(['mail:read'], { accounts: [solo.id] });
    const tutto = await nuovo(['mail:read']);
    for (const s of ['update_messages', 'create_draft', 'send_message', 'list_events', 'create_event']) expect((await usa(tutto, s)).errore, s).toContain('non permesso');
    expect((await usa(g, 'list_mailboxes')).dati.mailboxes).toHaveLength(1);
    expect((await usa(g, 'search_messages')).dati.messages.map((m: { mailbox_id: string }) => m.mailbox_id)).toEqual([solo.id]);
    const altra = conti.find((c) => c.email === ANNA)!;
    expect((await usa(g, 'search_messages', { mailbox_id: altra.id })).errore).toContain('non trovata');
    const suo = (await usa(tutto, 'search_messages', { mailbox_id: altra.id })).dati.messages[0].id;
    for (const s of ['read_message', 'check_message']) expect((await usa(g, s, { id: suo })).errore).toContain('non trovata');
  });
  it('riordina ma non elimina mai davvero', async () => {
    const g = await nuovo(['mail:organize']);
    const id = conti[0]!.id;
    const [m] = (await usa(g, 'search_messages', { mailbox_id: id })).dati.messages;
    expect((await usa(g, 'update_messages', { ids: [m.id], action: 'mark_read' })).dati).toEqual({ updated: 1 });
    expect((await usa(g, 'update_messages', { ids: [m.id], action: 'trash' })).errore).toBeNull();
    const [c] = (await usa(g, 'search_messages', { mailbox_id: id, folder: 'Trash' })).dati.messages;
    expect(c.unread).toBe(false);
    expect((await usa(g, 'update_messages', { ids: [c.id], action: 'trash' })).errore).toContain('cestino');
    expect((await usa(g, 'update_messages', { ids: [c.id], action: 'delete' })).errore).toContain('sconosciuta');
    expect((await usa(g, 'update_messages', { ids: [c.id], action: 'move', folder: 'INBOX' })).errore).toBeNull();
  });
  it('aiuta a scrivere: legge la richiesta, consegna il testo e non spedisce', async () => {
    const id = conti[0]!.id;
    const ask = (x: object = {}) => api('POST', '/api/writing-help', { accountId: id, task: 'reply', written: '', wish: 'digli di sì', about: null, ...x });
    for (const t of (await api('GET', '/api/assistants')).json.tokens as AssistantView[]) await api('DELETE', `/api/assistants/${t.id}`);
    // Nobody could read it: no assistant, one that only reads, one that sees another mailbox.
    expect((await ask()).status).toBe(409);
    const reader = await nuovo(['mail:read']);
    await nuovo(['mail:draft'], { accounts: [conti[1]!.id] });
    expect((await ask()).status).toBe(409);
    const g = await nuovo(['mail:draft']);
    const [m] = (await usa(g, 'search_messages', { mailbox_id: id })).dati.messages;
    const [row] = (await api('GET', `/api/messages?folder=INBOX&accountId=${id}`)).json.messages;
    const about = { accountId: id, folder: row.folder, uid: row.uid, uidValidity: row.uidValidity };
    expect((await ask({ task: 'improve' })).status).toBe(400);
    const r = await ask({ about, written: 'Ciao Bruno' });
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    expect(new URL(r.json.url).searchParams.get('q')).toBe(r.json.prompt);
    expect(r.json.prompt).toContain(r.json.id);
    const state = async () => (await api('GET', `/api/writing-help/${r.json.id}`)).json;
    expect(await state()).toMatchObject({ state: 'waiting', text: '' });
    expect((await usa(reader, 'get_writing_request')).errore).toContain('non permesso');
    const q = (await usa(g, 'get_writing_request', { id: r.json.id })).dati;
    expect(q).toMatchObject({ id: r.json.id, wish: 'digli di sì', written_so_far: 'Ciao Bruno' });
    expect(q.replying_to.subject).toBe(m.subject);
    expect(await state()).toMatchObject({ state: 'read' });
    expect((await usa(g, 'answer_writing_request', { id: r.json.id, text: ' ' })).errore).toContain('vuoto');
    expect((await usa(g, 'answer_writing_request', { id: 'altra', text: 'x' })).errore).toContain('scaduta');
    expect((await usa(g, 'answer_writing_request', { id: r.json.id, text: 'Va bene.\r\n\r\nA giovedì' })).dati).toMatchObject({ delivered: true, note: expect.stringContaining('Non ripeterlo') });
    expect(await state()).toMatchObject({ state: 'done', text: 'Va bene.\n\nA giovedì', by: 'Claude' });
    expect((await api('GET', '/api/outbox')).json).toEqual([]);
    expect((await api('DELETE', `/api/writing-help/${r.json.id}`)).status).toBe(200);
    expect((await api('GET', `/api/writing-help/${r.json.id}`)).status).toBe(404);
  });
  it('riassume una conversazione, dal messaggio più vecchio', async () => {
    const id = conti[0]!.id;
    const g = await nuovo(['mail:draft']);
    const rows = (await api('GET', `/api/messages?folder=INBOX&accountId=${id}`)).json.messages.slice(0, 2) as { accountId: string; folder: string; uid: number; uidValidity: string; subject: string }[];
    const thread = rows.map((r) => ({ accountId: id, folder: r.folder, uid: r.uid, uidValidity: r.uidValidity }));
    const ask = (x: object) => api('POST', '/api/writing-help', { accountId: id, task: 'summary', written: '', wish: '', about: null, ...x });
    expect((await ask({})).status).toBe(400);
    const r = await ask({ thread });
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    const q = (await usa(g, 'get_writing_request', { id: r.json.id })).dati;
    expect(q.conversation.map((m: { subject: string }) => m.subject)).toEqual(rows.map((x) => x.subject));
    expect(q.language).toBe('it');
    expect((await usa(g, 'answer_writing_request', { id: r.json.id, text: 'In breve' })).dati).toMatchObject({ delivered: true });
    expect((await api('GET', `/api/writing-help/${r.json.id}`)).json).toMatchObject({ state: 'done', text: 'In breve' });
  });
  it('prepara bozze e risposte; spedisce solo con il suo permesso e lascia un minuto per ripensarci', async () => {
    const id = conti[0]!.id;
    const g = await nuovo(['mail:draft']);
    const [m] = (await usa(g, 'search_messages', { mailbox_id: id })).dati.messages;
    const b = await usa(g, 'create_draft', { mailbox_id: id, reply_to_id: m.id, body: 'Grazie <mille>,\n\nAnna' });
    expect(b.dati).toMatchObject({ to: 'Bruno <bruno@example.com>', subject: `Re: Offerta per ${ANNA}` });
    const crudoBozza = await imap(ANNA, async (c) => { await c.mailboxOpen('Drafts'); return (await c.fetchOne('*', { source: true }) as { source: Buffer }).source.toString(); });
    expect(crudoBozza).toContain(`In-Reply-To: <uno.${ANNA}>`);
    expect(crudoBozza).toContain('Grazie &lt;mille&gt;');
    expect((await usa(g, 'send_message', { mailbox_id: id, to: 'b@example.com', body: 'x' })).errore).toContain('non permesso');
    const s = await nuovo(['mail:send']);
    expect((await usa(s, 'send_message', { mailbox_id: id, body: 'x' })).errore).toContain('destinatario');
    expect((await usa(s, 'send_message', { mailbox_id: id, to: Array.from({ length: 21 }, (_, i) => `a${i}@example.com`).join(','), body: 'x' })).errore).toContain('20');
    const v = await usa(s, 'send_message', { mailbox_id: id, to: 'b@example.com', subject: 'Prova', body: 'ciao' });
    expect(Date.parse(v.dati.leaves_at) - Date.now()).toBeGreaterThan(50_000);
    const [x] = (await api('GET', '/api/outbox')).json;
    expect(x).toMatchObject({ subject: 'Prova', state: 'waiting' });
    expect(x.assistant).toBe('Claude');
    // The minute is only useful if the user knows: the alert comes right away and disappears if stopped. It says to whom, unless the user wants private alerts.
    const avvisi = () => avvisati.filter((p) => p.tag === `uscita:${x.id}` || (p.tags as string[] | undefined)?.includes(`uscita:${x.id}`));
    await expect.poll(avvisi).toMatchObject([{ title: '“Claude” sta per spedire un messaggio', url: '/?outbox=1' }]);
    expect(avvisi()[0]!.body).toContain('A b@example.com: Prova');
    expect((await api('POST', `/api/outbox/${x.id}/cancel`)).status).toBe(200);
    await expect.poll(avvisi).toMatchObject([{}, { type: 'clear' }]);
    await api('PUT', '/api/preferences', { notificationContent: 'minimal' });
    try {
      await usa(s, 'send_message', { mailbox_id: id, to: 'b@example.com', subject: 'Prova', body: 'ciao' });
      const [y] = (await api('GET', '/api/outbox')).json;
      const riservati = () => avvisati.filter((p) => p.tag === `uscita:${y.id}`);
      await expect.poll(riservati).toMatchObject([{ title: '“Claude” sta per spedire un messaggio' }]);
      expect(JSON.stringify(riservati())).not.toMatch(/b@example\.com|Prova/);
      expect((await api('POST', `/api/outbox/${y.id}/cancel`)).status).toBe(200);
    } finally {
      await api('PUT', '/api/preferences', { notificationContent: 'preview' });
    }
  });
  it('chi non c\'era sa che cosa è partito', async () => {
    const s = await nuovo(['mail:send']);
    await usa(s, 'send_message', { mailbox_id: conti[0]!.id, to: 'b@example.com', subject: 'Partita', body: 'ciao' });
    const [x] = (await api('GET', '/api/outbox')).json;
    expect((await api('POST', `/api/outbox/${x.id}/send-now`)).status).toBe(200);
    await expect.poll(() => avvisati.map((p) => p.title), { timeout: 15_000 }).toContain('“Claude” ha spedito un messaggio');
  });
  it('tiene un registro di ciò che fanno, senza oggetti né testi', async () => {
    const id = conti[0]!.id;
    const g = await nuovo(['mail:read'], { name: 'Curioso' });
    const [m] = (await usa(g, 'search_messages', { mailbox_id: id, query: 'parola-cercata' })).dati.messages.concat((await usa(g, 'search_messages', { mailbox_id: id })).dati.messages);
    for (let i = 0; i < 3; i++) await usa(g, 'read_message', { id: m.id });
    await usa(g, 'send_message', { mailbox_id: id, to: 'ladro@example.com', body: 'x' });
    const l = (await api('GET', '/api/assistants/activity')).json as { assistant: string; tool: string; mailbox: string; failed: boolean; times: number; detail: string }[];
    expect(l.filter((e) => e.assistant === 'Curioso')).toMatchObject([
      { tool: 'send_message', failed: true, times: 1 },
      { tool: 'read_message', mailbox: ANNA, failed: false, times: 3 },
      { tool: 'search_messages', mailbox: ANNA, failed: false, times: 2 },
    ]);
    expect(l.find((e) => e.tool === 'send_message' && !e.failed)).toMatchObject({ assistant: 'Claude', detail: 'b@example.com', mailbox: ANNA });
    expect(l.find((e) => e.tool === 'update_messages' && !e.failed)!.detail).toMatch(/^\w+:1$/);
    expect(JSON.stringify(ctx.righe('SELECT * FROM assistant_events'))).not.toMatch(/Partita|Offerta|parola-cercata|ladro/);
    expect((await ctx.inject({ method: 'GET', url: '/api/assistants/activity', headers: { authorization: `Bearer ${g}` } })).statusCode).toBe(401);
  });
  it('cambiando la password anche gli assistenti restano fuori', async () => {
    const g = await nuovo(['mail:read']);
    expect((await api('PUT', '/api/password', { current: PW, next: `${PW} nuova` })).status).toBe(200);
    expect((await chiedi(g, 'tools/list')).status).toBe(401);
    expect((await api('GET', '/api/assistants')).json.tokens).toEqual([]);
  });
});
