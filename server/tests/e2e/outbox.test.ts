import net from 'node:net';
import { DatabaseSync } from 'node:sqlite';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import { Motore, smtpFinto } from './engine.js';

/** Cancelling, scheduled sending, retries: a message must never get lost nor leave twice. */
const gm = inject('greenmail');
const [ELSA, HUGO] = ['elsa@example.com', 'hugo@example.com'];
let ctx: Motore;
let cookie = '';
let casella = '';
type Voce = { id: string; state: string; subject: string; to: { address: string }[]; sendAt: string; scheduled: boolean; error: string | null; attempts: number };

const conto = (smtpPort = gm.smtpPort) => {
  const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: ELSA, password: 'password-di-elsa' });
  return { name: 'Elsa', displayName: 'Elsa', email: ELSA, color: '#112233', imap: s(gm.imapPort), smtp: s(smtpPort), appendSent: true };
};
async function api<T>(method: string, url: string, body?: unknown, c = cookie): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', 'content-type': 'application/json' }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
async function invia(subject: string, extra: object = {}, url = '/api/send') {
  const f = new FormData();
  f.append('payload', JSON.stringify({ accountId: casella, to: HUGO, cc: '', bcc: 'nascosto@example.com', subject, html: `<p>${subject}</p>`, inReplyTo: null, references: [], forwardFrom: null, replaceDraft: null, answering: null, ...extra }));
  f.append('files', new Blob(['dati'], { type: 'text/plain' }), 'è un file.txt');
  const q = new Request('http://x/', { method: 'POST', body: f });
  const r = await ctx.inject({ method: 'POST', url, headers: { cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! }, payload: Buffer.from(await q.arrayBuffer()) });
  return { status: r.statusCode, json: JSON.parse(r.body) as { queued?: { id: string; sendAt: string; scheduled: boolean }; error?: string; savedToSent: boolean } };
}
async function in_casella(user: string, cartella: string) {
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user, pass: 'x' }, logger: false });
  c.on('error', () => {});
  await c.connect();
  await c.mailboxOpen(cartella);
  const l = await c.fetchAll('1:*', { source: true, envelope: true }).catch(() => []);
  await c.logout();
  return l.map((m) => ({ oggetto: m.envelope!.subject!, crudo: m.source!.toString() }));
}
const quanti = async (oggetto: string, user = HUGO, cartella = 'INBOX') => (await in_casella(user, cartella)).filter((m) => m.oggetto === oggetto).length;
const uscita = async () => (await api<Voce[]>('GET', '/api/outbox')).json;
const pausa = (ms: number) => new Promise((r) => setTimeout(r, ms));
const finche = async (f: () => Promise<boolean>, ms = 15_000) => {
  for (const t = Date.now(); Date.now() - t < ms; await pausa(200)) if (await f()) return true;
  return false;
};

beforeAll(async () => {
  ctx = new Motore();
  await ctx.avvia();
  cookie = await ctx.entra();
  const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: ELSA, pass: 'x' }, logger: false });
  await c.connect();
  for (const f of ['Sent', 'Drafts', 'Trash']) await c.mailboxCreate(f).catch(() => undefined);
  await c.logout();
  casella = (await api<{ id: string }>('POST', '/api/accounts', conto())).json.id;
});
afterAll(() => ctx.close());

describe('posta in uscita', () => {
  it('aspetta il tempo per annullare, poi parte una volta sola, senza rivelare il Bcc', async () => {
    const r = await invia('Con attesa', { undoSeconds: 2 });
    expect(r.json.queued).toMatchObject({ scheduled: false });
    expect(await uscita()).toMatchObject([{ state: 'waiting', subject: 'Con attesa', scheduled: false }]);
    expect(await quanti('Con attesa')).toBe(0);
    expect(await finche(async () => (await quanti('Con attesa')) > 0)).toBe(true);
    expect(await finche(async () => (await quanti('Con attesa', ELSA, 'Sent')) === 1)).toBe(true);
    await pausa(1000);
    expect(await quanti('Con attesa')).toBe(1);
    expect(await quanti('Con attesa', 'nascosto@example.com')).toBe(1);
    const m = (await in_casella(HUGO, 'INBOX')).find((x) => x.oggetto === 'Con attesa')!;
    expect(m.crudo).not.toMatch(/nascosto@example\.com[^]*\r\n\r\n/i);
    expect(m.crudo.toLowerCase()).not.toContain('\nbcc');
    expect(m.crudo).not.toMatch(/x-mailer|user-agent/i);
    expect(await uscita()).toEqual([]);
  });
  it('aspetta quanto si è scelto nelle impostazioni, fino a dieci minuti, e nel frattempo si può annullare', async () => {
    const p = (await api<{ preferences: object }>('GET', '/api/me')).json;
    const salva = async (undoSendSeconds: number) => (await api('PUT', '/api/preferences', { ...p.preferences, undoSendSeconds })).status;
    expect(await salva(300)).toBe(200);
    expect(await salva(601)).toBe(400);
    for (const [chiesti, veri] of [[300, 300], [5000, 600]] as const) {
      const prima = Date.now();
      const { queued } = (await invia('Attesa lunga', { undoSeconds: chiesti })).json;
      const attesa = (Date.parse(queued!.sendAt) - prima) / 1000;
      expect(attesa).toBeGreaterThan(veri - 1);
      expect(attesa).toBeLessThan(veri + 15);
      expect((await api('POST', `/api/outbox/${queued!.id}/cancel`, {})).status).toBe(200);
    }
    expect(await uscita()).toEqual([]);
    expect(await quanti('Attesa lunga')).toBe(0);
  });
  it('annullato non parte e torna in Bozze completo', async () => {
    const { queued } = (await invia('Da annullare', { undoSeconds: 3 })).json;
    const r = await api<{ draft: { uid: number; uidValidity: string } }>('POST', `/api/outbox/${queued!.id}/cancel`, {});
    expect(r.status).toBe(200);
    const d = await api<{ bcc: { address: string }[]; attachments: { filename: string }[]; html: string }>('GET', `/api/message?accountId=${casella}&folder=Drafts&uid=${r.json.draft.uid}&uidValidity=${r.json.draft.uidValidity}`);
    expect(d.json.bcc[0]!.address).toBe('nascosto@example.com');
    expect(d.json.attachments[0]!.filename).toBe('è un file.txt');
    await pausa(4000);
    expect(await quanti('Da annullare')).toBe(0);
    expect((await api('POST', `/api/outbox/${queued!.id}/cancel`, {})).status).toBe(410);
  });
  it('programmato: sopravvive a un arresto improvviso, sul disco è cifrato, e poi parte', async () => {
    const sendAt = new Date(Date.now() + 4000).toISOString();
    const r = await invia('Programmato segreto', { sendAt });
    expect(r.json.queued).toMatchObject({ sendAt, scheduled: true });
    const [riga] = ctx.righe('SELECT sealed, * FROM outbox');
    expect(Buffer.from(riga!.sealed as Uint8Array).toString('latin1')).not.toMatch(/Programmato|hugo|crudo/);
    await ctx.ferma('SIGKILL');
    await pausa(4500);
    expect(await quanti('Programmato segreto')).toBe(0);
    await ctx.avvia();
    expect(await finche(async () => (await quanti('Programmato segreto')) === 1)).toBe(true);
    await pausa(1000);
    expect(await quanti('Programmato segreto')).toBe(1);
  });
  it('"invia ora" anticipa un messaggio programmato; ore passate rifiutate', async () => {
    const { queued } = (await invia('Anticipato', { sendAt: new Date(Date.now() + 86_400_000).toISOString() })).json;
    expect((await api('POST', `/api/outbox/${queued!.id}/send-now`, {})).status).toBe(200);
    expect(await finche(async () => (await quanti('Anticipato')) === 1)).toBe(true);
    expect((await invia('Passato', { sendAt: '2020-01-01T00:00:00Z' })).status).toBe(400);
  });
  it('"invia ora" non aspetta la fine dei secondi per ripensarci', async () => {
    const { queued } = (await invia('Senza aspettare', { undoSeconds: 600 })).json;
    expect(queued).toMatchObject({ scheduled: false });
    expect((await api('POST', `/api/outbox/${queued!.id}/send-now`, {})).status).toBe(200);
    expect(await finche(async () => (await quanti('Senza aspettare')) === 1)).toBe(true);
  });
  it('un altro utente non vede né tocca la mia posta in uscita', async () => {
    const { queued } = (await invia('Solo mio', { sendAt: new Date(Date.now() + 86_400_000).toISOString() })).json;
    const altro = await ctx.entra('mallory');
    expect((await api('GET', '/api/outbox', undefined, altro)).json).toEqual([]);
    for (const [m, u] of [['POST', 'cancel'], ['POST', 'send-now']]) expect((await api(m!, `/api/outbox/${queued!.id}/${u}`, {}, altro)).status).toBe(410);
    expect((await api('DELETE', `/api/outbox/${queued!.id}`, undefined, altro)).status).toBe(410);
    expect((await uscita()).map((v) => v.subject)).toEqual(['Solo mio']);
    expect((await api('DELETE', `/api/outbox/${queued!.id}`)).status).toBe(200);
  });
  it('se il server SMTP non risponde riprova più tardi e non perde il messaggio', async () => {
    ctx.righe('SELECT 1');
    await ctx.ferma();
    const db = new DatabaseSync(`${ctx.dati}/posta.db`);
    const giusto = String((db.prepare('SELECT smtp FROM accounts').get() as { smtp: string }).smtp);
    db.prepare('UPDATE accounts SET smtp = ?').run(giusto.replace(/"port":\d+/, '"port":1'));
    db.close();
    await ctx.avvia();
    await invia('Rimandato', { undoSeconds: 1 });
    expect(await finche(async () => (await uscita())[0]?.attempts === 1 && (await uscita())[0]?.state === 'waiting')).toBe(true);
    expect((await uscita())[0]!.error).toMatch(/collegarsi/);
    await ctx.ferma();
    const db2 = new DatabaseSync(`${ctx.dati}/posta.db`);
    db2.prepare('UPDATE accounts SET smtp = ?').run(giusto);
    // Stop right during a send: we don't know whether it left, so it isn't resent automatically.
    db2.prepare("UPDATE outbox SET state = 'sending'").run();
    db2.close();
    await ctx.avvia();
    await pausa(1500);
    const [v] = await uscita();
    expect(v).toMatchObject({ state: 'failed', subject: 'Rimandato' });
    expect(await quanti('Rimandato')).toBe(0);
    expect((await api('POST', `/api/outbox/${v!.id}/send-now`, {})).status).toBe(200);
    expect(await finche(async () => (await quanti('Rimandato')) === 1)).toBe(true);
    expect(await finche(async () => (await uscita()).length === 0)).toBe(true);
  });
});

/** Changes the database with the server stopped. */
async function ritocca(sql: string, ...p: string[]) {
  await ctx.ferma();
  const db = new DatabaseSync(`${ctx.dati}/posta.db`);
  db.prepare(sql).run(...p);
  db.close();
  await ctx.avvia();
}
describe('copia in Inviati', () => {
  const imap = () => String(ctx.righe('SELECT imap FROM accounts')[0]!.imap);
  it.each([['dalla coda', 1], ['spedito subito', 0]])('se non riesce il messaggio non si rispedisce e la copia si riprova: %s', async (come, undoSeconds) => {
    const oggetto = `Senza copia, ${come}`;
    const giusto = imap();
    await ritocca('UPDATE accounts SET imap = ?', giusto.replace(/"port":\d+/, '"port":1'));
    await invia(oggetto, { undoSeconds });
    expect(await finche(async () => (await uscita())[0]?.state === 'sent')).toBe(true);
    const [v] = await uscita();
    expect(v).toMatchObject({ subject: oggetto, to: [{ address: HUGO }] });
    expect(v!.error).toMatch(/collegarsi/);
    expect(await quanti(oggetto)).toBe(1);
    expect((await api('POST', `/api/outbox/${v!.id}/cancel`, {})).status).toBe(410);
    await ritocca('UPDATE accounts SET imap = ?', giusto);
    expect((await api('POST', `/api/outbox/${v!.id}/send-now`, {})).status).toBe(200);
    expect(await finche(async () => (await uscita()).length === 0)).toBe(true);
    expect(await quanti(oggetto, ELSA, 'Sent')).toBe(1);
    expect(await quanti(oggetto)).toBe(1);
    // Identical to what left, so without Bcc.
    expect((await in_casella(ELSA, 'Sent')).find((m) => m.oggetto === oggetto)!.crudo.toLowerCase()).not.toContain('\nbcc');
  });
  it('se il server si ferma proprio dopo averla salvata non ne fa una seconda, né rispedisce', async () => {
    const giusto = imap();
    await ritocca('UPDATE accounts SET imap = ?', giusto.replace(/"port":\d+/, '"port":1'));
    await invia('Copia doppia', { undoSeconds: 1 });
    expect(await finche(async () => (await uscita())[0]?.state === 'sent')).toBe(true);
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: ELSA, pass: 'x' }, logger: false });
    await c.connect();
    await c.append('Sent', Buffer.from((await in_casella(HUGO, 'INBOX')).find((m) => m.oggetto === 'Copia doppia')!.crudo));
    await c.logout();
    await ritocca("UPDATE outbox SET state = 'saving'");
    await ritocca('UPDATE accounts SET imap = ?', giusto);
    const [v] = await uscita();
    if (v) await api('POST', `/api/outbox/${v.id}/send-now`, {});
    expect(await finche(async () => (await uscita()).length === 0)).toBe(true);
    expect(await quanti('Copia doppia', ELSA, 'Sent')).toBe(1);
    expect(await quanti('Copia doppia')).toBe(1);
  });
  it('invio senza conferma: non riprova da solo e il consiglio dipende da chi salva la copia', async () => {
    // Takes the whole message and closes without saying whether it accepted it.
    let arrivati = 0;
    const s = net.createServer((k) => {
      let dati = false;
      k.on('error', () => {}).write('220 finto\r\n');
      k.on('data', (b) => {
        const t = b.toString('latin1');
        if (dati) return void (/\.\r\n$/.test(t) && (arrivati++, k.destroy()));
        for (const r of t.split('\r\n').filter(Boolean)) {
          if (/^DATA/i.test(r)) dati = true;
          k.write(/^EHLO/i.test(r) ? '250-finto\r\n250 AUTH PLAIN LOGIN\r\n' : /^AUTH/i.test(r) ? '235 ok\r\n' : dati ? '354 dimmi\r\n' : '250 ok\r\n');
        }
      });
    });
    await new Promise<void>((ok) => s.listen(0, '127.0.0.1', ok));
    const giusto = String(ctx.righe('SELECT smtp FROM accounts')[0]!.smtp);
    await ritocca('UPDATE accounts SET smtp = ?', giusto.replace(/"port":\d+/, `"port":${(s.address() as net.AddressInfo).port}`));
    for (const [copia, dice] of [[1, /Inviati non lo vedresti/], [0, /guarda in Inviati/]] as const) {
      await ritocca(`UPDATE accounts SET append_sent = ${copia}`);
      await invia(`Incerto ${copia}`, { undoSeconds: 1 });
      expect(await finche(async () => (await uscita())[0]?.state === 'failed')).toBe(true);
      const [v] = await uscita();
      expect(v!.error).toMatch(dice);
      // The same advice if it was the server that stopped.
      await ritocca("UPDATE outbox SET state = 'sending'");
      expect((await uscita())[0]).toMatchObject({ state: 'failed', error: expect.stringMatching(dice) });
      expect((await api('DELETE', `/api/outbox/${v!.id}`)).status).toBe(200);
    }
    expect(arrivati).toBe(2);
    s.close();
    await ritocca('UPDATE accounts SET smtp = ?, append_sent = 1', giusto);
  });
});

describe('affidabilità degli invii', () => {
  let giusto = '';
  const verso = (porta: number) => ritocca('UPDATE accounts SET smtp = ?', giusto.replace(/"port":\d+/, `"port":${porta}`));
  beforeAll(() => { giusto = String(ctx.righe('SELECT smtp FROM accounts')[0]!.smtp); });
  afterAll(() => ritocca('UPDATE accounts SET smtp = ?', giusto));
  const scarta = async () => { for (const v of await uscita()) await api('DELETE', `/api/outbox/${v.id}`); };

  it('una casella con posta in uscita non si toglie, in qualunque stato sia', async () => {
    const r = await invia('Unica copia', { sendAt: new Date(Date.now() + 3_600_000).toISOString() });
    for (const stato of ['waiting', 'failed', 'sent']) {
      await ritocca(`UPDATE outbox SET state = '${stato}', due = ${Date.now() + 3_600_000}`);
      const e = await api<{ error: string }>('DELETE', `/api/accounts/${casella}`);
      expect(e.status).toBe(409);
      expect(e.json.error).toMatch(/un messaggio in uscita/);
      expect(await uscita()).toMatchObject([{ id: r.json.queued!.id, state: stato }]);
    }
    await scarta();
    const altra = (await api<{ id: string }>('POST', '/api/accounts', { ...conto(), name: 'Altra' })).json.id;
    expect((await api('DELETE', `/api/accounts/${altra}`)).status).toBe(200);
    expect((await api('DELETE', `/api/accounts/${altra}`)).status).toBe(404);
  });
  it('spegnendo il server l\'invio in corso finisce, e non riparte', async () => {
    const s = await smtpFinto(1500);
    await verso(s.porta);
    await invia('Durante lo spegnimento', { undoSeconds: 1 });
    expect(await finche(async () => s.arrivati === 1)).toBe(true);
    await ctx.ferma('SIGTERM');
    expect(ctx.righe("SELECT state FROM outbox WHERE state IN ('sending', 'waiting', 'failed')")).toEqual([]);
    await ctx.avvia();
    await pausa(1500);
    expect(await uscita()).toEqual([]);
    expect(s.arrivati).toBe(1);
    s.chiudi();
  });
  it('tanti messaggi insieme partono pochi alla volta, e tutti', async () => {
    const s = await smtpFinto(300);
    await verso(s.porta);
    for (let i = 0; i < 12; i++) await invia(`Tanti ${i}`, { sendAt: new Date(Date.now() + 3_600_000).toISOString() });
    await ritocca(`UPDATE outbox SET due = ${Date.now()}`);
    expect(await finche(async () => (await uscita()).length === 0, 30_000)).toBe(true);
    expect(s.arrivati).toBe(12);
    expect(s.massimo).toBeLessThanOrEqual(4);
    s.chiudi();
  });
  it('invio immediato rifiutato: l\'errore torna a chi scrive; se non c\'è più, il messaggio resta nella coda', async () => {
    const s = await smtpFinto(1000, '554 non lo voglio');
    await verso(s.porta);
    const r = await invia('Rifiutato', { undoSeconds: 0 });
    expect(r.status).toBeGreaterThanOrEqual(400);
    expect(await finche(async () => (await uscita()).length === 0)).toBe(true);
    // The connection drops before the answer.
    const f = new FormData();
    f.append('payload', JSON.stringify({ accountId: casella, to: HUGO, cc: '', bcc: '', subject: 'Se ne va', html: '<p>x</p>', inReplyTo: null, references: [], forwardFrom: null, replaceDraft: null, answering: null, undoSeconds: 0 }));
    const via = new AbortController();
    const p = fetch(ctx.base.replace('localhost', '127.0.0.1') + '/api/send', { method: 'POST', headers: { cookie, 'x-posta': '1' }, body: f, signal: via.signal }).catch(() => null);
    expect(await finche(async () => s.arrivati === 2)).toBe(true);
    expect(await uscita()).toMatchObject([{ state: 'sending', subject: 'Se ne va' }]);
    via.abort();
    await p;
    expect(await finche(async () => (await uscita())[0]?.state === 'failed')).toBe(true);
    await scarta();
    s.chiudi();
  });
  it('se il database non accetta l\'esito ci riprova, senza rispedire', async () => {
    const s = await smtpFinto(0, '554 non lo voglio');
    await verso(s.porta);
    const db = new DatabaseSync(`${ctx.dati}/posta.db`);
    db.exec("CREATE TRIGGER guasto BEFORE UPDATE ON outbox WHEN NEW.state = 'failed' BEGIN SELECT RAISE(ABORT, 'disco pieno'); END");
    await invia('Esito non scritto', { undoSeconds: 1 });
    expect(await finche(async () => s.arrivati === 1)).toBe(true);
    await pausa(500);
    expect(await uscita()).toMatchObject([{ state: 'sending' }]);
    db.exec('DROP TRIGGER guasto');
    db.close();
    expect(await finche(async () => (await uscita())[0]?.state === 'failed')).toBe(true);
    expect(s.arrivati).toBe(1);
    await scarta();
    s.chiudi();
  });
});

describe('password delle caselle', () => {
  it('non si mandano a un server con un certificato non valido', async () => {
    const c = conto();
    Object.assign(c.imap, { port: gm.imapsPort, tls: 'tls' });
    const r = await api<{ error: string }>('POST', '/api/accounts/test', { account: c });
    expect(r.status).toBe(502);
    expect(r.json.error).toMatch(/cifrata non riuscita/);
  });
  it('non si mandano in chiaro se il server non offre STARTTLS', async () => {
    const c = conto();
    c.imap.tls = 'starttls';
    expect((await api<{ error: string }>('POST', '/api/accounts/test', { account: c })).status).toBe(502);
    const d = conto();
    d.smtp.tls = 'starttls';
    expect((await api<{ error: string }>('POST', '/api/accounts/test', { account: d })).status).toBe(502);
  });
  it('sono cifrate nel database e non si possono dirottare verso un altro server', async () => {
    expect(JSON.stringify(ctx.righe('SELECT imap, smtp, hex(imap_password) a, hex(smtp_password) b FROM accounts'))).not.toContain('password-di-elsa');
    expect(Buffer.from(ctx.righe('SELECT imap_password p FROM accounts')[0]!.p as Uint8Array).toString('latin1')).not.toContain('password-di-elsa');
    const c = conto();
    c.imap.host = 'localhost';
    c.imap.password = '';
    for (const r of [await api<{ error: string }>('PUT', `/api/accounts/${casella}`, c), await api<{ error: string }>('POST', '/api/accounts/test', { account: c, id: casella })]) {
      expect(r.status).toBe(400);
      expect(r.json.error).toMatch(/scrivi di nuovo la password/);
    }
    const uguale = conto();
    uguale.imap.password = uguale.smtp.password = '';
    expect((await api('PUT', `/api/accounts/${casella}`, uguale)).status).toBe(200);
  });
});
