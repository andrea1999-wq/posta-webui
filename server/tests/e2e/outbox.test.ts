import net from 'node:net';
import { DatabaseSync } from 'node:sqlite';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import { Engine, fakeSmtp } from './engine.js';

/** Cancelling, scheduled sending, retries: a message must never get lost nor leave twice. */
const gm = inject('greenmail');
const [ELSA, HUGO] = ['elsa@example.com', 'hugo@example.com'];
let ctx: Engine;
let cookie = '';
let mailbox = '';
type EventEntry = {
  id: string;
  state: string;
  subject: string;
  to: { address: string }[];
  sendAt: string;
  scheduled: boolean;
  error: string | null;
  attempts: number;
};

const accountForm = (smtpPort = gm.smtpPort) => {
  const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: ELSA, password: 'password-di-elsa' });
  return {
    name: 'Elsa',
    displayName: 'Elsa',
    email: ELSA,
    color: '#112233',
    imap: s(gm.imapPort),
    smtp: s(smtpPort),
    appendSent: true,
  };
};
async function api<T>(method: string, url: string, body?: unknown, c = cookie): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie: c, 'x-posta': '1', 'content-type': 'application/json' },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
async function send(subject: string, extra: object = {}, url = '/api/send') {
  const f = new FormData();
  f.append(
    'payload',
    JSON.stringify({
      accountId: mailbox,
      to: HUGO,
      cc: '',
      bcc: 'nascosto@example.com',
      subject,
      html: `<p>${subject}</p>`,
      inReplyTo: null,
      references: [],
      forwardFrom: null,
      replaceDraft: null,
      answering: null,
      ...extra,
    }),
  );
  f.append('files', new Blob(['dati'], { type: 'text/plain' }), 'è un file.txt');
  const q = new Request('http://x/', { method: 'POST', body: f });
  const r = await ctx.inject({
    method: 'POST',
    url,
    headers: { cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
    payload: Buffer.from(await q.arrayBuffer()),
  });
  return {
    status: r.statusCode,
    json: JSON.parse(r.body) as {
      queued?: { id: string; sendAt: string; scheduled: boolean };
      error?: string;
      savedToSent: boolean;
    },
  };
}
async function in_mailbox(user: string, folder: string) {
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
  await c.mailboxOpen(folder);
  const l = await c.fetchAll('1:*', { source: true, envelope: true }).catch(() => []);
  await c.logout();
  return l.map((m) => ({ oggetto: m.envelope!.subject!, crudo: m.source!.toString() }));
}
const howMany = async (subject: string, user = HUGO, folder = 'INBOX') =>
  (await in_mailbox(user, folder)).filter((m) => m.oggetto === subject).length;
const outgoing = async () => (await api<EventEntry[]>('GET', '/api/outbox')).json;
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
const waitUntil = async (f: () => Promise<boolean>, ms = 15_000) => {
  for (const t = Date.now(); Date.now() - t < ms; await pause(200)) if (await f()) return true;
  return false;
};

beforeAll(async () => {
  ctx = new Engine();
  await ctx.startUp();
  cookie = await ctx.enter();
  const c = new ImapFlow({
    host: gm.host,
    port: gm.imapPort,
    secure: false,
    doSTARTTLS: false,
    auth: { user: ELSA, pass: 'x' },
    logger: false,
  });
  await c.connect();
  for (const f of ['Sent', 'Drafts', 'Trash']) await c.mailboxCreate(f).catch(() => undefined);
  await c.logout();
  mailbox = (await api<{ id: string }>('POST', '/api/accounts', accountForm())).json.id;
});
afterAll(() => ctx.close());

describe('posta in uscita', () => {
  it('aspetta il tempo per annullare, poi parte una volta sola, senza rivelare il Bcc', async () => {
    const r = await send('Con attesa', { undoSeconds: 2 });
    expect(r.json.queued).toMatchObject({ scheduled: false });
    expect(await outgoing()).toMatchObject([{ state: 'waiting', subject: 'Con attesa', scheduled: false }]);
    expect(await howMany('Con attesa')).toBe(0);
    expect(await waitUntil(async () => (await howMany('Con attesa')) > 0)).toBe(true);
    expect(await waitUntil(async () => (await howMany('Con attesa', ELSA, 'Sent')) === 1)).toBe(true);
    await pause(1000);
    expect(await howMany('Con attesa')).toBe(1);
    expect(await howMany('Con attesa', 'nascosto@example.com')).toBe(1);
    const m = (await in_mailbox(HUGO, 'INBOX')).find((x) => x.oggetto === 'Con attesa')!;
    expect(m.crudo).not.toMatch(/nascosto@example\.com[^]*\r\n\r\n/i);
    expect(m.crudo.toLowerCase()).not.toContain('\nbcc');
    expect(m.crudo).not.toMatch(/x-mailer|user-agent/i);
    expect(await outgoing()).toEqual([]);
  });
  it('aspetta quanto si è scelto nelle impostazioni, fino a dieci minuti, e nel frattempo si può annullare', async () => {
    const p = (await api<{ preferences: object }>('GET', '/api/me')).json;
    const save = async (undoSendSeconds: number) =>
      (await api('PUT', '/api/preferences', { ...p.preferences, undoSendSeconds })).status;
    expect(await save(300)).toBe(200);
    expect(await save(601)).toBe(400);
    for (const [requested, actual] of [
      [300, 300],
      [5000, 600],
    ] as const) {
      const before = Date.now();
      const { queued } = (await send('Attesa lunga', { undoSeconds: requested })).json;
      const wait = (Date.parse(queued!.sendAt) - before) / 1000;
      expect(wait).toBeGreaterThan(actual - 1);
      expect(wait).toBeLessThan(actual + 15);
      expect((await api('POST', `/api/outbox/${queued!.id}/cancel`, {})).status).toBe(200);
    }
    expect(await outgoing()).toEqual([]);
    expect(await howMany('Attesa lunga')).toBe(0);
  });
  it('annullato non parte e torna in Bozze completo', async () => {
    const { queued } = (await send('Da annullare', { undoSeconds: 3 })).json;
    const r = await api<{ draft: { uid: number; uidValidity: string } }>(
      'POST',
      `/api/outbox/${queued!.id}/cancel`,
      {},
    );
    expect(r.status).toBe(200);
    const d = await api<{ bcc: { address: string }[]; attachments: { filename: string }[]; html: string }>(
      'GET',
      `/api/message?accountId=${mailbox}&folder=Drafts&uid=${r.json.draft.uid}&uidValidity=${r.json.draft.uidValidity}`,
    );
    expect(d.json.bcc[0]!.address).toBe('nascosto@example.com');
    expect(d.json.attachments[0]!.filename).toBe('è un file.txt');
    await pause(4000);
    expect(await howMany('Da annullare')).toBe(0);
    expect((await api('POST', `/api/outbox/${queued!.id}/cancel`, {})).status).toBe(410);
  });
  it('programmato: sopravvive a un arresto improvviso, sul disco è cifrato, e poi parte', async () => {
    const sendAt = new Date(Date.now() + 4000).toISOString();
    const r = await send('Programmato segreto', { sendAt });
    expect(r.json.queued).toMatchObject({ sendAt, scheduled: true });
    const [row] = ctx.rows('SELECT sealed, * FROM outbox');
    expect(Buffer.from(row!.sealed as Uint8Array).toString('latin1')).not.toMatch(/Programmato|hugo|crudo/);
    await ctx.stop('SIGKILL');
    await pause(4500);
    expect(await howMany('Programmato segreto')).toBe(0);
    await ctx.startUp();
    expect(await waitUntil(async () => (await howMany('Programmato segreto')) === 1)).toBe(true);
    await pause(1000);
    expect(await howMany('Programmato segreto')).toBe(1);
  });
  it('"invia ora" anticipa un messaggio programmato; ore passate rifiutate', async () => {
    const { queued } = (await send('Anticipato', { sendAt: new Date(Date.now() + 86_400_000).toISOString() })).json;
    expect((await api('POST', `/api/outbox/${queued!.id}/send-now`, {})).status).toBe(200);
    expect(await waitUntil(async () => (await howMany('Anticipato')) === 1)).toBe(true);
    expect((await send('Passato', { sendAt: '2020-01-01T00:00:00Z' })).status).toBe(400);
  });
  it('"invia ora" non aspetta la fine dei secondi per ripensarci', async () => {
    const { queued } = (await send('Senza aspettare', { undoSeconds: 600 })).json;
    expect(queued).toMatchObject({ scheduled: false });
    expect((await api('POST', `/api/outbox/${queued!.id}/send-now`, {})).status).toBe(200);
    expect(await waitUntil(async () => (await howMany('Senza aspettare')) === 1)).toBe(true);
  });
  it('un altro utente non vede né tocca la mia posta in uscita', async () => {
    const { queued } = (await send('Solo mio', { sendAt: new Date(Date.now() + 86_400_000).toISOString() })).json;
    const other = await ctx.enter('mallory');
    expect((await api('GET', '/api/outbox', undefined, other)).json).toEqual([]);
    for (const [m, u] of [
      ['POST', 'cancel'],
      ['POST', 'send-now'],
    ])
      expect((await api(m!, `/api/outbox/${queued!.id}/${u}`, {}, other)).status).toBe(410);
    expect((await api('DELETE', `/api/outbox/${queued!.id}`, undefined, other)).status).toBe(410);
    expect((await outgoing()).map((v) => v.subject)).toEqual(['Solo mio']);
    expect((await api('DELETE', `/api/outbox/${queued!.id}`)).status).toBe(200);
  });
  it('se il server SMTP non risponde riprova più tardi e non perde il messaggio', async () => {
    ctx.rows('SELECT 1');
    await ctx.stop();
    const db = new DatabaseSync(`${ctx.data}/posta.db`);
    const correct = String((db.prepare('SELECT smtp FROM accounts').get() as { smtp: string }).smtp);
    db.prepare('UPDATE accounts SET smtp = ?').run(correct.replace(/"port":\d+/, '"port":1'));
    db.close();
    await ctx.startUp();
    await send('Rimandato', { undoSeconds: 1 });
    expect(
      await waitUntil(async () => (await outgoing())[0]?.attempts === 1 && (await outgoing())[0]?.state === 'waiting'),
    ).toBe(true);
    expect((await outgoing())[0]!.error).toMatch(/collegarsi/);
    await ctx.stop();
    const db2 = new DatabaseSync(`${ctx.data}/posta.db`);
    db2.prepare('UPDATE accounts SET smtp = ?').run(correct);
    // Stop right during a send: we don't know whether it left, so it isn't resent automatically.
    db2.prepare("UPDATE outbox SET state = 'sending'").run();
    db2.close();
    await ctx.startUp();
    await pause(1500);
    const [v] = await outgoing();
    expect(v).toMatchObject({ state: 'failed', subject: 'Rimandato' });
    expect(await howMany('Rimandato')).toBe(0);
    expect((await api('POST', `/api/outbox/${v!.id}/send-now`, {})).status).toBe(200);
    expect(await waitUntil(async () => (await howMany('Rimandato')) === 1)).toBe(true);
    expect(await waitUntil(async () => (await outgoing()).length === 0)).toBe(true);
  });
});

/** Changes the database with the server stopped. */
async function touchUp(sql: string, ...p: string[]) {
  await ctx.stop();
  const db = new DatabaseSync(`${ctx.data}/posta.db`);
  db.prepare(sql).run(...p);
  db.close();
  await ctx.startUp();
}
describe('copia in Inviati', () => {
  const imap = () => String(ctx.rows('SELECT imap FROM accounts')[0]!.imap);
  it.each([
    ['dalla coda', 1],
    ['spedito subito', 0],
  ])('se non riesce il messaggio non si rispedisce e la copia si riprova: %s', async (how, undoSeconds) => {
    const subject = `Senza copia, ${how}`;
    const correct = imap();
    await touchUp('UPDATE accounts SET imap = ?', correct.replace(/"port":\d+/, '"port":1'));
    await send(subject, { undoSeconds });
    expect(await waitUntil(async () => (await outgoing())[0]?.state === 'sent')).toBe(true);
    const [v] = await outgoing();
    expect(v).toMatchObject({ subject: subject, to: [{ address: HUGO }] });
    expect(v!.error).toMatch(/collegarsi/);
    expect(await howMany(subject)).toBe(1);
    expect((await api('POST', `/api/outbox/${v!.id}/cancel`, {})).status).toBe(410);
    await touchUp('UPDATE accounts SET imap = ?', correct);
    expect((await api('POST', `/api/outbox/${v!.id}/send-now`, {})).status).toBe(200);
    expect(await waitUntil(async () => (await outgoing()).length === 0)).toBe(true);
    expect(await howMany(subject, ELSA, 'Sent')).toBe(1);
    expect(await howMany(subject)).toBe(1);
    // Identical to what left, so without Bcc.
    expect((await in_mailbox(ELSA, 'Sent')).find((m) => m.oggetto === subject)!.crudo.toLowerCase()).not.toContain(
      '\nbcc',
    );
  });
  it('se il server si ferma proprio dopo averla salvata non ne fa una seconda, né rispedisce', async () => {
    const correct = imap();
    await touchUp('UPDATE accounts SET imap = ?', correct.replace(/"port":\d+/, '"port":1'));
    await send('Copia doppia', { undoSeconds: 1 });
    expect(await waitUntil(async () => (await outgoing())[0]?.state === 'sent')).toBe(true);
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: ELSA, pass: 'x' },
      logger: false,
    });
    await c.connect();
    await c.append(
      'Sent',
      Buffer.from((await in_mailbox(HUGO, 'INBOX')).find((m) => m.oggetto === 'Copia doppia')!.crudo),
    );
    await c.logout();
    await touchUp("UPDATE outbox SET state = 'saving'");
    await touchUp('UPDATE accounts SET imap = ?', correct);
    const [v] = await outgoing();
    if (v) await api('POST', `/api/outbox/${v.id}/send-now`, {});
    expect(await waitUntil(async () => (await outgoing()).length === 0)).toBe(true);
    expect(await howMany('Copia doppia', ELSA, 'Sent')).toBe(1);
    expect(await howMany('Copia doppia')).toBe(1);
  });
  it('invio senza conferma: non riprova da solo e il consiglio dipende da chi salva la copia', async () => {
    // Takes the whole message and closes without saying whether it accepted it.
    let arrived = 0;
    const s = net.createServer((k) => {
      let data = false;
      k.on('error', () => {}).write('220 finto\r\n');
      k.on('data', (b) => {
        const t = b.toString('latin1');
        if (data) return void (/\.\r\n$/.test(t) && (arrived++, k.destroy()));
        for (const r of t.split('\r\n').filter(Boolean)) {
          if (/^DATA/i.test(r)) data = true;
          k.write(
            /^EHLO/i.test(r)
              ? '250-finto\r\n250 AUTH PLAIN LOGIN\r\n'
              : /^AUTH/i.test(r)
                ? '235 ok\r\n'
                : data
                  ? '354 dimmi\r\n'
                  : '250 ok\r\n',
          );
        }
      });
    });
    await new Promise<void>((ok) => s.listen(0, '127.0.0.1', ok));
    const correct = String(ctx.rows('SELECT smtp FROM accounts')[0]!.smtp);
    await touchUp(
      'UPDATE accounts SET smtp = ?',
      correct.replace(/"port":\d+/, `"port":${(s.address() as net.AddressInfo).port}`),
    );
    for (const [copy, says] of [
      [1, /Inviati non lo vedresti/],
      [0, /guarda in Inviati/],
    ] as const) {
      await touchUp(`UPDATE accounts SET append_sent = ${copy}`);
      await send(`Incerto ${copy}`, { undoSeconds: 1 });
      expect(await waitUntil(async () => (await outgoing())[0]?.state === 'failed')).toBe(true);
      const [v] = await outgoing();
      expect(v!.error).toMatch(says);
      // The same advice if it was the server that stopped.
      await touchUp("UPDATE outbox SET state = 'sending'");
      expect((await outgoing())[0]).toMatchObject({ state: 'failed', error: expect.stringMatching(says) });
      expect((await api('DELETE', `/api/outbox/${v!.id}`)).status).toBe(200);
    }
    expect(arrived).toBe(2);
    s.close();
    await touchUp('UPDATE accounts SET smtp = ?, append_sent = 1', correct);
  });
});

describe('affidabilità degli invii', () => {
  let correct = '';
  const usePort = (port: number) =>
    touchUp('UPDATE accounts SET smtp = ?', correct.replace(/"port":\d+/, `"port":${port}`));
  beforeAll(() => {
    correct = String(ctx.rows('SELECT smtp FROM accounts')[0]!.smtp);
  });
  afterAll(() => touchUp('UPDATE accounts SET smtp = ?', correct));
  const discard = async () => {
    for (const v of await outgoing()) await api('DELETE', `/api/outbox/${v.id}`);
  };

  it('una casella con posta in uscita non si toglie, in qualunque stato sia', async () => {
    const r = await send('Unica copia', { sendAt: new Date(Date.now() + 3_600_000).toISOString() });
    for (const state of ['waiting', 'failed', 'sent']) {
      await touchUp(`UPDATE outbox SET state = '${state}', due = ${Date.now() + 3_600_000}`);
      const e = await api<{ error: string }>('DELETE', `/api/accounts/${mailbox}`);
      expect(e.status).toBe(409);
      expect(e.json.error).toMatch(/un messaggio in uscita/);
      expect(await outgoing()).toMatchObject([{ id: r.json.queued!.id, state: state }]);
    }
    await discard();
    const otherOne = (await api<{ id: string }>('POST', '/api/accounts', { ...accountForm(), name: 'Altra' })).json.id;
    expect((await api('DELETE', `/api/accounts/${otherOne}`)).status).toBe(200);
    expect((await api('DELETE', `/api/accounts/${otherOne}`)).status).toBe(404);
  });
  it("spegnendo il server l'invio in corso finisce, e non riparte", async () => {
    const s = await fakeSmtp(1500);
    await usePort(s.port);
    await send('Durante lo spegnimento', { undoSeconds: 1 });
    expect(await waitUntil(async () => s.arrived === 1)).toBe(true);
    await ctx.stop('SIGTERM');
    expect(ctx.rows("SELECT state FROM outbox WHERE state IN ('sending', 'waiting', 'failed')")).toEqual([]);
    await ctx.startUp();
    await pause(1500);
    expect(await outgoing()).toEqual([]);
    expect(s.arrived).toBe(1);
    s.close();
  });
  it('tanti messaggi insieme partono pochi alla volta, e tutti', async () => {
    const s = await fakeSmtp(300);
    await usePort(s.port);
    for (let i = 0; i < 12; i++) await send(`Tanti ${i}`, { sendAt: new Date(Date.now() + 3_600_000).toISOString() });
    await touchUp(`UPDATE outbox SET due = ${Date.now()}`);
    expect(await waitUntil(async () => (await outgoing()).length === 0, 30_000)).toBe(true);
    expect(s.arrived).toBe(12);
    expect(s.maximum).toBeLessThanOrEqual(4);
    s.close();
  });
  it("invio immediato rifiutato: l'errore torna a chi scrive; se non c'è più, il messaggio resta nella coda", async () => {
    const s = await fakeSmtp(1000, '554 non lo voglio');
    await usePort(s.port);
    const r = await send('Rifiutato', { undoSeconds: 0 });
    expect(r.status).toBeGreaterThanOrEqual(400);
    expect(await waitUntil(async () => (await outgoing()).length === 0)).toBe(true);
    // The connection drops before the answer.
    const f = new FormData();
    f.append(
      'payload',
      JSON.stringify({
        accountId: mailbox,
        to: HUGO,
        cc: '',
        bcc: '',
        subject: 'Se ne va',
        html: '<p>x</p>',
        inReplyTo: null,
        references: [],
        forwardFrom: null,
        replaceDraft: null,
        answering: null,
        undoSeconds: 0,
      }),
    );
    const hangUp = new AbortController();
    const p = fetch(ctx.base.replace('localhost', '127.0.0.1') + '/api/send', {
      method: 'POST',
      headers: { cookie, 'x-posta': '1' },
      body: f,
      signal: hangUp.signal,
    }).catch(() => null);
    expect(await waitUntil(async () => s.arrived === 2)).toBe(true);
    expect(await outgoing()).toMatchObject([{ state: 'sending', subject: 'Se ne va' }]);
    hangUp.abort();
    await p;
    expect(await waitUntil(async () => (await outgoing())[0]?.state === 'failed')).toBe(true);
    await discard();
    s.close();
  });
  it("se il database non accetta l'esito ci riprova, senza rispedire", async () => {
    const s = await fakeSmtp(0, '554 non lo voglio');
    await usePort(s.port);
    const db = new DatabaseSync(`${ctx.data}/posta.db`);
    db.exec(
      "CREATE TRIGGER guasto BEFORE UPDATE ON outbox WHEN NEW.state = 'failed' BEGIN SELECT RAISE(ABORT, 'disco pieno'); END",
    );
    await send('Esito non scritto', { undoSeconds: 1 });
    expect(await waitUntil(async () => s.arrived === 1)).toBe(true);
    await pause(500);
    expect(await outgoing()).toMatchObject([{ state: 'sending' }]);
    db.exec('DROP TRIGGER guasto');
    db.close();
    expect(await waitUntil(async () => (await outgoing())[0]?.state === 'failed')).toBe(true);
    expect(s.arrived).toBe(1);
    await discard();
    s.close();
  });
});

describe('password delle caselle', () => {
  it('non si mandano a un server con un certificato non valido', async () => {
    const c = accountForm();
    Object.assign(c.imap, { port: gm.imapsPort, tls: 'tls' });
    const r = await api<{ error: string }>('POST', '/api/accounts/test', { account: c });
    expect(r.status).toBe(502);
    expect(r.json.error).toMatch(/cifrata non riuscita/);
  });
  it('non si mandano in chiaro se il server non offre STARTTLS', async () => {
    const c = accountForm();
    c.imap.tls = 'starttls';
    expect((await api<{ error: string }>('POST', '/api/accounts/test', { account: c })).status).toBe(502);
    const d = accountForm();
    d.smtp.tls = 'starttls';
    expect((await api<{ error: string }>('POST', '/api/accounts/test', { account: d })).status).toBe(502);
  });
  it('sono cifrate nel database e non si possono dirottare verso un altro server', async () => {
    expect(
      JSON.stringify(ctx.rows('SELECT imap, smtp, hex(imap_password) a, hex(smtp_password) b FROM accounts')),
    ).not.toContain('password-di-elsa');
    expect(
      Buffer.from(ctx.rows('SELECT imap_password p FROM accounts')[0]!.p as Uint8Array).toString('latin1'),
    ).not.toContain('password-di-elsa');
    const c = accountForm();
    c.imap.host = 'localhost';
    c.imap.password = '';
    for (const r of [
      await api<{ error: string }>('PUT', `/api/accounts/${mailbox}`, c),
      await api<{ error: string }>('POST', '/api/accounts/test', { account: c, id: mailbox }),
    ]) {
      expect(r.status).toBe(400);
      expect(r.json.error).toMatch(/scrivi di nuovo la password/);
    }
    const sameAccount = accountForm();
    sameAccount.imap.password = sameAccount.smtp.password = '';
    expect((await api('PUT', `/api/accounts/${mailbox}`, sameAccount)).status).toBe(200);
  });
});
