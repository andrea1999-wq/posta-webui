import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import { Engine, fakeSmtp } from './engine.js';

/** Copies, restores and cancelled updates: the data really comes back and no message leaves twice. */
const gm = inject('greenmail');
const PASSWORD = 'cavallo batteria graffetta';
const TOMORROW = () => new Date(Date.now() + 86_400_000).toISOString();
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
const waitUntil = async (f: () => Promise<boolean> | boolean, ms = 15_000) => {
  for (const t = Date.now(); Date.now() - t < ms; await pause(150)) if (await f()) return true;
  return false;
};
class UserCard {
  cookie = '';
  mailbox = '';
  constructor(
    readonly m: Engine,
    readonly email: string,
  ) {}
  async api<T>(method: string, url: string, body?: unknown) {
    const r = await this.m.inject({
      method,
      url,
      headers: { cookie: this.cookie, 'x-posta': '1', 'content-type': 'application/json' },
      payload: body === undefined ? undefined : JSON.stringify(body),
    });
    return {
      status: r.statusCode,
      json: (r.body.startsWith('{') || r.body.startsWith('[') ? JSON.parse(r.body) : null) as T,
      cookie: r.cookies[0]?.split(';')[0],
    };
  }
  async connect(smtp = gm.smtpPort) {
    const s = (port: number) => ({
      host: gm.host,
      port,
      tls: 'none',
      user: this.email,
      password: 'password-della-casella',
    });
    this.mailbox = (
      await this.api<{ id: string }>('POST', '/api/accounts', {
        name: 'Mia',
        displayName: '',
        email: this.email,
        color: '#112233',
        imap: s(gm.imapPort),
        smtp: s(smtp),
        appendSent: false,
      })
    ).json.id;
    expect(this.mailbox).toBeTruthy();
  }
  async send(subject: string, extra: object) {
    const f = new FormData();
    f.append(
      'payload',
      JSON.stringify({
        accountId: this.mailbox,
        to: 'chi@example.com',
        cc: '',
        bcc: '',
        subject,
        html: '<p>x</p>',
        inReplyTo: null,
        references: [],
        forwardFrom: null,
        replaceDraft: null,
        answering: null,
        ...extra,
      }),
    );
    const q = new Request('http://x/', { method: 'POST', body: f });
    const r = await this.m.inject({
      method: 'POST',
      url: '/api/send',
      headers: { cookie: this.cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
      payload: Buffer.from(await q.arrayBuffer()),
    });
    expect(r.statusCode, r.body).toBe(200);
  }
  outgoing = async () =>
    (await this.api<{ id: string; subject: string; state: string; error: string | null }[]>('GET', '/api/outbox')).json;
}
const halfDone = (accountId: string, extra: object = {}) => ({
  accountId,
  to: 'a@example.com',
  cc: '',
  bcc: '',
  subject: 'A metà',
  html: '<p>testo segretissimo</p>',
  inReplyTo: null,
  references: [],
  forwardFrom: null,
  forwardAttachments: [],
  replaceDraft: null,
  answering: null,
  files: ['foto.png'],
  ...extra,
});

describe('copia e ripristino', () => {
  let m: Engine;
  let p: UserCard;
  let copy: string;
  beforeAll(async () => {
    m = new Engine({ POSTA_REGISTRAZIONE: 'aperta' });
    await m.startUp();
    p = new UserCard(m, 'copie@example.com');
    const r = await p.api('POST', '/auth/password/register', { username: 'anna', password: PASSWORD });
    expect(r.status).toBe(200);
    p.cookie = r.cookie!;
    await p.connect();
    await p.send('Per domani', { sendAt: TOMORROW() });
    expect((await p.api('PUT', '/api/autosaves/salvataggio-1', halfDone(p.mailbox))).status).toBe(200);
    copy = path.join(m.data, 'copia.db');
    expect(m.command(['copia', copy]).code).toBe(0);
  });
  afterAll(() => m.close());

  it("verifica: dice che cosa c'è, e non tocca niente", () => {
    const before = fs.readdirSync(m.data).sort();
    const fingerprint = fs.readFileSync(copy);
    const r = m.command(['verifica', copy]);
    expect(r.text).toMatch(
      /La copia è buona.*1 utente, 1 casella, 0 calendari collegati, 1 messaggio in uscita, 1 a metà/,
    );
    expect(r.code).toBe(0);
    expect(fs.readdirSync(m.data).sort()).toEqual(before);
    expect(fs.readFileSync(copy).equals(fingerprint)).toBe(true);
  });
  it('chiave sbagliata, file tagliato, vuoto, estraneo o mancante: si rifiuta e i dati restano', async () => {
    const cut = path.join(m.data, 'tagliata.db');
    fs.writeFileSync(cut, fs.readFileSync(copy).subarray(0, Math.floor(fs.statSync(copy).size / 2)));
    const stranger = path.join(m.data, 'estraneo.db');
    const e = new DatabaseSync(stranger);
    e.exec('CREATE TABLE x (y)');
    e.close();
    const empty = path.join(m.data, 'vuota.db');
    fs.writeFileSync(empty, '');
    await m.stop();
    const data = fs.readFileSync(path.join(m.data, 'posta.db'));
    for (const c of ['verifica', 'ripristina']) {
      for (const [file, env, says] of [
        [copy, { POSTA_CHIAVE: 'x'.repeat(40) }, /non si legge con questa chiave/],
        [cut, {}, /rovinata/],
        [empty, {}, /vuota/],
        [stranger, {}, /non è una copia di Posta/],
        ['/non/esiste', {}, /non c'è/],
      ] as const) {
        const r = m.command([c, file], env as Record<string, string>);
        expect(r.code, `${c} ${file}`).not.toBe(0);
        expect(r.text).toMatch(says);
      }
    }
    expect(fs.readFileSync(path.join(m.data, 'posta.db')).equals(data)).toBe(true);
    expect(fs.readdirSync(m.data).filter((f) => f.startsWith('.'))).toEqual([]);
    await m.startUp();
  });
  it('con Posta accesa non si ripristina', async () => {
    const r = m.command(['ripristina', copy]);
    expect(r.text).toMatch(/fermala/);
    expect(r.code).not.toBe(0);
    expect((await p.api('GET', '/api/me')).status).toBe(200);
  });
  it('dopo il disastro tornano accesso, casella e testi; ciò che aspettava di partire aspetta una conferma', async () => {
    await p.api('DELETE', '/api/autosaves/salvataggio-1');
    await p.send('Scritto dopo la copia', { sendAt: TOMORROW() });
    await m.stop();
    const r = m.command(['ripristina', copy]);
    expect(r.text).toMatch(/Dati ripristinati/);
    expect(r.code).toBe(0);
    const before = fs.readdirSync(m.data).find((f) => /^posta\.db\.prima-\d+$/.test(f))!;
    expect(before).toBeTruthy();
    expect(fs.statSync(path.join(m.data, 'posta.db')).mode & 0o777).toBe(0o600);
    await m.startUp();
    const e = await p.api('POST', '/auth/password/login', { username: 'anna', password: PASSWORD, code: '' });
    expect(e.status).toBe(200);
    p.cookie = e.cookie!;
    // The mailbox password decrypts: the mail server accepts it.
    const c = (await p.api<{ folders: { path: string }[]; error?: string }[]>('GET', '/api/folders')).json[0]!;
    expect(c.error).toBeUndefined();
    expect(c.folders.map((f) => f.path)).toContain('INBOX');
    expect((await p.api<{ html: string }>('GET', '/api/autosaves/salvataggio-1')).json.html).toContain(
      'testo segretissimo',
    );
    expect(await p.outgoing()).toMatchObject([
      {
        subject: 'Per domani',
        state: 'failed',
        error: expect.stringMatching(/copia ripristinata.*Potrebbe essere partito/),
      },
    ]);
    // The previous data is still good too.
    expect(m.command(['verifica', path.join(m.data, before)]).text).toMatch(/2 messaggi in uscita/);
  });
  it('un database rovinato si può sostituire', async () => {
    await m.stop();
    fs.writeFileSync(path.join(m.data, 'posta.db'), 'non sono più un database');
    expect(m.command(['ripristina', copy]).code).toBe(0);
    await m.startUp();
    expect(
      (await p.api('POST', '/auth/password/login', { username: 'anna', password: PASSWORD, code: '' })).status,
    ).toBe(200);
  });
});

describe('messaggi a metà', () => {
  let m: Engine;
  let a: UserCard;
  let b: UserCard;
  beforeAll(async () => {
    m = new Engine();
    await m.startUp();
    [a, b] = [new UserCard(m, 'meta@example.com'), new UserCard(m, 'altri@example.com')];
    a.cookie = await m.enter('anna');
    b.cookie = await m.enter('bruno');
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: a.email, pass: 'x' },
      logger: false,
    });
    await c.connect();
    await c.mailboxCreate('Drafts').catch(() => undefined);
    await c.logout();
    await a.connect();
  });
  afterAll(() => m.close());
  const listing = async (p: UserCard) => (await p.api<{ id: string; subject: string }[]>('GET', '/api/autosaves')).json;

  it('sopravvivono a un arresto improvviso, cifrati, e li vede solo chi scrive', async () => {
    expect(
      (
        await a.api(
          'PUT',
          '/api/autosaves/primo-salvataggio',
          halfDone(a.mailbox, {
            html: '<div data-firma="">-- <br>Anna</div><p>testo segretissimo</p><img src=x onerror=alert(1)><script>alert(2)</script>',
          }),
        )
      ).status,
    ).toBe(200);
    await m.stop();
    for (const f of fs.readdirSync(m.data))
      expect(fs.readFileSync(path.join(m.data, f)).includes('segretissimo'), f).toBe(false);
    await m.startUp();
    expect(await listing(a)).toMatchObject([{ id: 'primo-salvataggio', subject: 'A metà' }]);
    const x = (await a.api<Record<string, unknown>>('GET', '/api/autosaves/primo-salvataggio')).json;
    expect(x).toMatchObject({ to: 'a@example.com', files: ['foto.png'], accountId: a.mailbox });
    expect(x.html).toContain('segretissimo');
    expect(x.html).not.toMatch(/onerror|<script/);
    expect(await listing(b)).toEqual([]);
    expect((await b.api('GET', '/api/autosaves/primo-salvataggio')).status).toBe(404);
    await b.api('DELETE', '/api/autosaves/primo-salvataggio');
    await b.api('PUT', '/api/autosaves/primo-salvataggio', halfDone('x', { subject: 'Suo' }));
    expect(await listing(a)).toMatchObject([{ subject: 'A metà' }]);
  });
  it("spariscono quando il messaggio parte; se l'invio è rifiutato restano", async () => {
    const f = { undoSeconds: 0, autosave: 'primo-salvataggio' };
    const form = new FormData();
    form.append(
      'payload',
      JSON.stringify({
        accountId: a.mailbox,
        to: '',
        cc: '',
        bcc: '',
        subject: 'x',
        html: 'x',
        inReplyTo: null,
        references: [],
        forwardFrom: null,
        replaceDraft: null,
        answering: null,
        ...f,
      }),
    );
    const q = new Request('http://x/', { method: 'POST', body: form });
    expect(
      (
        await m.inject({
          method: 'POST',
          url: '/api/send',
          headers: { cookie: a.cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! },
          payload: Buffer.from(await q.arrayBuffer()),
        })
      ).statusCode,
    ).toBe(400);
    expect(await listing(a)).toHaveLength(1);
    await a.send('Finito', f);
    expect(await listing(a)).toEqual([]);
  });
  it('non crescono senza fine e gli id strani si rifiutano', async () => {
    for (let i = 0; i < 25; i++)
      await a.api('PUT', `/api/autosaves/numero-${100 + i}`, halfDone(a.mailbox, { subject: `n${i}` }));
    const l = await listing(a);
    expect(l).toHaveLength(20);
    expect(l.map((x) => x.subject)).toContain('n24');
    for (const id of ['corto', 'con%20spazio', 'x'.repeat(65)])
      expect((await a.api('PUT', `/api/autosaves/${id}`, halfDone(a.mailbox))).status).toBe(400);
  });
});

/** The real script, with paths in a temporary folder and a fake `systemctl`. */
describe('aggiornamento del server', () => {
  const GOOD = 'exec "$POSTA_BIN" "$@"';
  /** Crashes by itself `dopo` seconds after the condition becomes true. */
  const drops = (condition: string, after: number) =>
    `"$POSTA_BIN" "$@" & P=$!; trap 'kill -TERM $P; wait $P; exit' TERM; until ${condition}; do sleep 0.1; done; sleep ${after} & wait $!; kill -KILL $P; exit 1`;
  async function update(
    latest: string,
    prepare: (p: UserCard) => Promise<void>,
    meanwhile: (p: UserCard) => Promise<void> = async () => {},
  ) {
    const s = await fakeSmtp(0);
    const m = new Engine();
    await m.startUp();
    const p = new UserCard(m, 'aggiorna@example.com');
    p.cookie = await m.enter();
    await p.connect(s.port);
    await prepare(p);
    await m.stop();
    const T = fs.mkdtempSync(path.join(m.data, '..', 'posta-aggiorna-'));
    const write = (f: string, t: string) => (
      fs.mkdirSync(path.dirname(f), { recursive: true }),
      fs.writeFileSync(f, t, { mode: 0o755 })
    );
    const port = new URL(m.base).port;
    write(`${T}/opt/posta/posta`, `#!/bin/bash\n${GOOD}\n`);
    write(`${T}/pacchetto/posta`, `#!/bin/bash\n${latest.replaceAll('DATI', m.data)}\n`);
    write(`${T}/pacchetto/web/index.html`, 'nuova');
    write(
      `${T}/bin/systemctl`,
      `#!/bin/bash
P=${T}/pid; vivo() { [ -s $P ] && kill -0 $(cat $P) 2>/dev/null; }
case $1 in
  start) vivo || { setsid ${T}/opt/posta/posta > ${T}/diario 2>&1 < /dev/null & echo $! > $P; };;
  stop) if vivo; then kill -TERM $(cat $P); while vivo; do sleep 0.1; done; fi;;
  is-active) vivo;;
esac
`,
    );
    const script = fs
      .readFileSync(path.resolve(import.meta.dirname, '../../../deploy/update/inside.sh'), 'utf8')
      .replaceAll('/var/lib/posta.prima', `${T}/prima`)
      .replaceAll('/var/lib/posta', m.data)
      .replaceAll('/opt/posta', `${T}/opt/posta`)
      .replaceAll('/root/', `${T}/`)
      .replaceAll(':8080', `:${port}`)
      .replace('chown -R root:root "$N"', 'true');
    expect(script).not.toMatch(/ \/(opt|root|var)/);
    write(`${T}/dentro.sh`, script);
    const env = {
      ...process.env,
      PATH: `${T}/bin:${process.env.PATH}`,
      POSTA_ASCOLTO: `127.0.0.1:${port}`,
      POSTA_INDIRIZZO: m.base,
      POSTA_CHIAVE: m.key,
      POSTA_DATI: m.data,
      POSTA_WEB: '/nessuna',
      POSTA_HOST_INTERNI: '1',
      POSTA_SVILUPPO: '1',
    };
    const outputOf = (cmd: string, args: string[]) =>
      new Promise<{ code: number | null; text: string }>((ok) => {
        let text = '';
        const c = spawn(cmd, args, { env, stdio: ['ignore', 'pipe', 'pipe'] });
        for (const x of [c.stdout, c.stderr]) x.on('data', (d) => (text += String(d)));
        c.on('exit', (code) => ok({ code, text }));
      });
    expect((await outputOf('tar', ['-C', `${T}/pacchetto`, '-czf', `${T}/posta-nuova.tgz`, '.'])).code).toBe(0);
    await outputOf('systemctl', ['start', 'posta']);
    expect(
      await waitUntil(() =>
        fetch(`http://127.0.0.1:${port}/healthz`).then(
          (r) => r.ok,
          () => false,
        ),
      ),
    ).toBe(true);
    const outcome = outputOf('bash', [`${T}/dentro.sh`, '9.9.9']);
    await meanwhile(p);
    return {
      s,
      p,
      m,
      ...(await outcome),
      web: () => fs.existsSync(`${T}/opt/posta/web/index.html`),
      end: async () => {
        await outputOf('systemctl', ['stop', 'posta']);
        s.close();
        await m.close();
        fs.rmSync(T, { recursive: true, force: true });
      },
    };
  }
  const between = (seconds: number) => (p: UserCard) =>
    p.send("Durante l'aggiornamento", { sendAt: new Date(Date.now() + seconds * 1000).toISOString() });
  const onTrial = (m: Engine) => fs.existsSync(path.join(m.data, 'in-prova'));

  it('riuscito: in prova non spedisce e non accetta richieste, poi spedisce una volta', async () => {
    const r = await update(GOOD, between(3), async (p) => {
      expect(await waitUntil(() => onTrial(p.m))).toBe(true);
      expect(
        await waitUntil(async () => (await p.api('GET', '/api/me').catch(() => ({ status: 0 }))).status === 503),
      ).toBe(true);
    });
    expect(r.text).toMatch(/in funzione la 9\.9\.9/);
    expect(r.code).toBe(0);
    expect(r.web()).toBe(true);
    expect(onTrial(r.m)).toBe(false);
    expect(await waitUntil(() => r.s.arrived === 1)).toBe(true);
    await pause(1000);
    expect(r.s.arrived).toBe(1);
    expect(await r.p.outgoing()).toEqual([]);
    await r.end();
  });
  it('caduta mentre era in prova: non aveva spedito, quindi spedisce la versione di prima, una volta', async () => {
    const r = await update(drops('[ -e DATI/in-prova ]', 3), between(3));
    expect(r.text).toMatch(/tornata la versione di prima/);
    expect(r.code).not.toBe(0);
    expect(r.web()).toBe(false);
    expect(await waitUntil(() => r.s.arrived === 1)).toBe(true);
    await pause(1000);
    expect(r.s.arrived).toBe(1);
    expect(await r.p.outgoing()).toEqual([]);
    await r.end();
  });
  it('caduta dopo la conferma: il messaggio già partito non riparte, e lo si dice', async () => {
    const r = await update(
      drops('[ -e DATI/in-prova ] && until [ ! -e DATI/in-prova ]; do sleep 0.1; done', 2),
      between(3),
    );
    expect(r.text).toMatch(/tornata la versione di prima/);
    expect(r.s.arrived).toBe(1);
    await pause(1500);
    expect(r.s.arrived).toBe(1);
    expect(await r.p.outgoing()).toMatchObject([
      { state: 'failed', error: expect.stringMatching(/aggiornamento di Posta è stato annullato.*guarda in Inviati/) },
    ]);
    expect(fs.existsSync(path.join(r.m.data, 'tornata-indietro'))).toBe(false);
    await r.end();
  });
  it('un segno dimenticato non tiene ferma Posta', async () => {
    const m = new Engine();
    const f = path.join(m.data, 'in-prova');
    fs.writeFileSync(f, '');
    fs.utimesSync(f, new Date(Date.now() - 3_600_000), new Date(Date.now() - 3_600_000));
    await m.startUp();
    expect((await m.inject({ method: 'GET', url: '/api/me' })).statusCode).toBe(401);
    expect(fs.existsSync(f)).toBe(false);
    await m.close();
  });
});
