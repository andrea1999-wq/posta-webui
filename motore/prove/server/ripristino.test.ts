import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import { Motore, smtpFinto } from './motore.js';

/** Copie, ripristino e aggiornamenti annullati: i dati tornano davvero e nessun messaggio parte due volte. */
const gm = inject('greenmail');
const PASSWORD = 'cavallo batteria graffetta';
const DOMANI = () => new Date(Date.now() + 86_400_000).toISOString();
const pausa = (ms: number) => new Promise((r) => setTimeout(r, ms));
const finche = async (f: () => Promise<boolean> | boolean, ms = 15_000) => {
  for (const t = Date.now(); Date.now() - t < ms; await pausa(150)) if (await f()) return true;
  return false;
};
class Persona {
  cookie = '';
  casella = '';
  constructor(readonly m: Motore, readonly email: string) {}
  async api<T>(method: string, url: string, body?: unknown) {
    const r = await this.m.inject({ method, url, headers: { cookie: this.cookie, 'x-posta': '1', 'content-type': 'application/json' }, payload: body === undefined ? undefined : JSON.stringify(body) });
    return { status: r.statusCode, json: (r.body.startsWith('{') || r.body.startsWith('[') ? JSON.parse(r.body) : null) as T, cookie: r.cookies[0]?.split(';')[0] };
  }
  async collega(smtp = gm.smtpPort) {
    const s = (port: number) => ({ host: gm.host, port, tls: 'none', user: this.email, password: 'password-della-casella' });
    this.casella = (await this.api<{ id: string }>('POST', '/api/accounts', { name: 'Mia', displayName: '', email: this.email, color: '#112233', imap: s(gm.imapPort), smtp: s(smtp), appendSent: false })).json.id;
    expect(this.casella).toBeTruthy();
  }
  async invia(subject: string, extra: object) {
    const f = new FormData();
    f.append('payload', JSON.stringify({ accountId: this.casella, to: 'chi@example.com', cc: '', bcc: '', subject, html: '<p>x</p>', inReplyTo: null, references: [], forwardFrom: null, replaceDraft: null, answering: null, ...extra }));
    const q = new Request('http://x/', { method: 'POST', body: f });
    const r = await this.m.inject({ method: 'POST', url: '/api/send', headers: { cookie: this.cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! }, payload: Buffer.from(await q.arrayBuffer()) });
    expect(r.statusCode, r.body).toBe(200);
  }
  uscita = async () => (await this.api<{ id: string; subject: string; state: string; error: string | null }[]>('GET', '/api/outbox')).json;
}
const aMeta = (accountId: string, extra: object = {}) => ({ accountId, to: 'a@example.com', cc: '', bcc: '', subject: 'A metà', html: '<p>testo segretissimo</p>', inReplyTo: null, references: [], forwardFrom: null, forwardAttachments: [], replaceDraft: null, answering: null, files: ['foto.png'], ...extra });

describe('copia e ripristino', () => {
  let m: Motore;
  let p: Persona;
  let copia: string;
  beforeAll(async () => {
    m = new Motore({ POSTA_REGISTRAZIONE: 'aperta' });
    await m.avvia();
    p = new Persona(m, 'copie@example.com');
    const r = await p.api('POST', '/auth/password/register', { username: 'anna', password: PASSWORD });
    expect(r.status).toBe(200);
    p.cookie = r.cookie!;
    await p.collega();
    await p.invia('Per domani', { sendAt: DOMANI() });
    expect((await p.api('PUT', '/api/autosaves/salvataggio-1', aMeta(p.casella))).status).toBe(200);
    copia = path.join(m.dati, 'copia.db');
    expect(m.comando(['copia', copia]).codice).toBe(0);
  });
  afterAll(() => m.close());

  it('verifica: dice che cosa c\'è, e non tocca niente', () => {
    const prima = fs.readdirSync(m.dati).sort();
    const impronta = fs.readFileSync(copia);
    const r = m.comando(['verifica', copia]);
    expect(r.testo).toMatch(/La copia è buona.*1 utente, 1 casella, 0 calendari collegati, 1 messaggio in uscita, 1 a metà/);
    expect(r.codice).toBe(0);
    expect(fs.readdirSync(m.dati).sort()).toEqual(prima);
    expect(fs.readFileSync(copia).equals(impronta)).toBe(true);
  });
  it('chiave sbagliata, file tagliato, vuoto, estraneo o mancante: si rifiuta e i dati restano', async () => {
    const tagliata = path.join(m.dati, 'tagliata.db');
    fs.writeFileSync(tagliata, fs.readFileSync(copia).subarray(0, Math.floor(fs.statSync(copia).size / 2)));
    const estraneo = path.join(m.dati, 'estraneo.db');
    const e = new DatabaseSync(estraneo);
    e.exec('CREATE TABLE x (y)');
    e.close();
    const vuota = path.join(m.dati, 'vuota.db');
    fs.writeFileSync(vuota, '');
    await m.ferma();
    const dati = fs.readFileSync(path.join(m.dati, 'posta.db'));
    for (const c of ['verifica', 'ripristina']) {
      for (const [file, env, dice] of [[copia, { POSTA_CHIAVE: 'x'.repeat(40) }, /non si legge con questa chiave/], [tagliata, {}, /rovinata/], [vuota, {}, /vuota/], [estraneo, {}, /non è una copia di Posta/], ['/non/esiste', {}, /non c'è/]] as const) {
        const r = m.comando([c, file], env as Record<string, string>);
        expect(r.codice, `${c} ${file}`).not.toBe(0);
        expect(r.testo).toMatch(dice);
      }
    }
    expect(fs.readFileSync(path.join(m.dati, 'posta.db')).equals(dati)).toBe(true);
    expect(fs.readdirSync(m.dati).filter((f) => f.startsWith('.'))).toEqual([]);
    await m.avvia();
  });
  it('con Posta accesa non si ripristina', async () => {
    const r = m.comando(['ripristina', copia]);
    expect(r.testo).toMatch(/fermala/);
    expect(r.codice).not.toBe(0);
    expect((await p.api('GET', '/api/me')).status).toBe(200);
  });
  it('dopo il disastro tornano accesso, casella e testi; ciò che aspettava di partire aspetta una conferma', async () => {
    await p.api('DELETE', '/api/autosaves/salvataggio-1');
    await p.invia('Scritto dopo la copia', { sendAt: DOMANI() });
    await m.ferma();
    const r = m.comando(['ripristina', copia]);
    expect(r.testo).toMatch(/Dati ripristinati/);
    expect(r.codice).toBe(0);
    const prima = fs.readdirSync(m.dati).find((f) => /^posta\.db\.prima-\d+$/.test(f))!;
    expect(prima).toBeTruthy();
    expect(fs.statSync(path.join(m.dati, 'posta.db')).mode & 0o777).toBe(0o600);
    await m.avvia();
    const e = await p.api('POST', '/auth/password/login', { username: 'anna', password: PASSWORD, code: '' });
    expect(e.status).toBe(200);
    p.cookie = e.cookie!;
    // La password della casella si decifra: il server di posta la accetta.
    const c = (await p.api<{ folders: { path: string }[]; error?: string }[]>('GET', '/api/folders')).json[0]!;
    expect(c.error).toBeUndefined();
    expect(c.folders.map((f) => f.path)).toContain('INBOX');
    expect((await p.api<{ html: string }>('GET', '/api/autosaves/salvataggio-1')).json.html).toContain('testo segretissimo');
    expect(await p.uscita()).toMatchObject([{ subject: 'Per domani', state: 'failed', error: expect.stringMatching(/copia ripristinata.*Potrebbe essere partito/) }]);
    // Anche i dati di prima sono ancora buoni.
    expect(m.comando(['verifica', path.join(m.dati, prima)]).testo).toMatch(/2 messaggi in uscita/);
  });
  it('un database rovinato si può sostituire', async () => {
    await m.ferma();
    fs.writeFileSync(path.join(m.dati, 'posta.db'), 'non sono più un database');
    expect(m.comando(['ripristina', copia]).codice).toBe(0);
    await m.avvia();
    expect((await p.api('POST', '/auth/password/login', { username: 'anna', password: PASSWORD, code: '' })).status).toBe(200);
  });
});

describe('messaggi a metà', () => {
  let m: Motore;
  let a: Persona;
  let b: Persona;
  beforeAll(async () => {
    m = new Motore();
    await m.avvia();
    [a, b] = [new Persona(m, 'meta@example.com'), new Persona(m, 'altri@example.com')];
    a.cookie = await m.entra('anna');
    b.cookie = await m.entra('bruno');
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: a.email, pass: 'x' }, logger: false });
    await c.connect();
    await c.mailboxCreate('Drafts').catch(() => undefined);
    await c.logout();
    await a.collega();
  });
  afterAll(() => m.close());
  const elenco = async (p: Persona) => (await p.api<{ id: string; subject: string }[]>('GET', '/api/autosaves')).json;

  it('sopravvivono a un arresto improvviso, cifrati, e li vede solo chi scrive', async () => {
    expect((await a.api('PUT', '/api/autosaves/primo-salvataggio', aMeta(a.casella, { html: '<div data-firma="">-- <br>Anna</div><p>testo segretissimo</p><img src=x onerror=alert(1)><script>alert(2)</script>' }))).status).toBe(200);
    await m.ferma();
    for (const f of fs.readdirSync(m.dati)) expect(fs.readFileSync(path.join(m.dati, f)).includes('segretissimo'), f).toBe(false);
    await m.avvia();
    expect(await elenco(a)).toMatchObject([{ id: 'primo-salvataggio', subject: 'A metà' }]);
    const x = (await a.api<Record<string, unknown>>('GET', '/api/autosaves/primo-salvataggio')).json;
    expect(x).toMatchObject({ to: 'a@example.com', files: ['foto.png'], accountId: a.casella });
    expect(x.html).toContain('segretissimo');
    expect(x.html).not.toMatch(/onerror|<script/);
    expect(await elenco(b)).toEqual([]);
    expect((await b.api('GET', '/api/autosaves/primo-salvataggio')).status).toBe(404);
    await b.api('DELETE', '/api/autosaves/primo-salvataggio');
    await b.api('PUT', '/api/autosaves/primo-salvataggio', aMeta('x', { subject: 'Suo' }));
    expect(await elenco(a)).toMatchObject([{ subject: 'A metà' }]);
  });
  it('spariscono quando il messaggio parte; se l\'invio è rifiutato restano', async () => {
    const f = { undoSeconds: 0, autosave: 'primo-salvataggio' };
    const prova = new FormData();
    prova.append('payload', JSON.stringify({ accountId: a.casella, to: '', cc: '', bcc: '', subject: 'x', html: 'x', inReplyTo: null, references: [], forwardFrom: null, replaceDraft: null, answering: null, ...f }));
    const q = new Request('http://x/', { method: 'POST', body: prova });
    expect((await m.inject({ method: 'POST', url: '/api/send', headers: { cookie: a.cookie, 'x-posta': '1', 'content-type': q.headers.get('content-type')! }, payload: Buffer.from(await q.arrayBuffer()) })).statusCode).toBe(400);
    expect(await elenco(a)).toHaveLength(1);
    await a.invia('Finito', f);
    expect(await elenco(a)).toEqual([]);
  });
  it('non crescono senza fine e gli id strani si rifiutano', async () => {
    for (let i = 0; i < 25; i++) await a.api('PUT', `/api/autosaves/numero-${100 + i}`, aMeta(a.casella, { subject: `n${i}` }));
    const l = await elenco(a);
    expect(l).toHaveLength(20);
    expect(l.map((x) => x.subject)).toContain('n24');
    for (const id of ['corto', 'con%20spazio', 'x'.repeat(65)]) expect((await a.api('PUT', `/api/autosaves/${id}`, aMeta(a.casella))).status).toBe(400);
  });
});

/** Lo script vero, con percorsi in una cartella temporanea e un `systemctl` finto. */
describe('aggiornamento del server', () => {
  const BUONA = 'exec "$POSTA_BIN" "$@"';
  /** Cade da sola `dopo` secondi dopo che è vera la condizione. */
  const cade = (condizione: string, dopo: number) => `"$POSTA_BIN" "$@" & P=$!; trap 'kill -TERM $P; wait $P; exit' TERM; until ${condizione}; do sleep 0.1; done; sleep ${dopo} & wait $!; kill -KILL $P; exit 1`;
  async function aggiorna(nuova: string, prepara: (p: Persona) => Promise<void>, intanto: (p: Persona) => Promise<void> = async () => {}) {
    const s = await smtpFinto(0);
    const m = new Motore();
    await m.avvia();
    const p = new Persona(m, 'aggiorna@example.com');
    p.cookie = await m.entra();
    await p.collega(s.porta);
    await prepara(p);
    await m.ferma();
    const T = fs.mkdtempSync(path.join(m.dati, '..', 'posta-aggiorna-'));
    const scrivi = (f: string, t: string) => (fs.mkdirSync(path.dirname(f), { recursive: true }), fs.writeFileSync(f, t, { mode: 0o755 }));
    const porta = new URL(m.base).port;
    scrivi(`${T}/opt/posta/posta`, `#!/bin/bash\n${BUONA}\n`);
    scrivi(`${T}/pacchetto/posta`, `#!/bin/bash\n${nuova.replaceAll('DATI', m.dati)}\n`);
    scrivi(`${T}/pacchetto/web/index.html`, 'nuova');
    scrivi(`${T}/bin/systemctl`, `#!/bin/bash
P=${T}/pid; vivo() { [ -s $P ] && kill -0 $(cat $P) 2>/dev/null; }
case $1 in
  start) vivo || { setsid ${T}/opt/posta/posta > ${T}/diario 2>&1 < /dev/null & echo $! > $P; };;
  stop) if vivo; then kill -TERM $(cat $P); while vivo; do sleep 0.1; done; fi;;
  is-active) vivo;;
esac
`);
    const script = fs.readFileSync(path.resolve(import.meta.dirname, '../../../installazione/aggiorna/dentro.sh'), 'utf8')
      .replaceAll('/var/lib/posta.prima', `${T}/prima`).replaceAll('/var/lib/posta', m.dati).replaceAll('/opt/posta', `${T}/opt/posta`).replaceAll('/root/', `${T}/`).replaceAll(':8080', `:${porta}`).replace('chown -R root:root "$N"', 'true');
    expect(script).not.toMatch(/ \/(opt|root|var)/);
    scrivi(`${T}/dentro.sh`, script);
    const env = { ...process.env, PATH: `${T}/bin:${process.env.PATH}`, POSTA_ASCOLTO: `127.0.0.1:${porta}`, POSTA_INDIRIZZO: m.base, POSTA_CHIAVE: m.chiave, POSTA_DATI: m.dati, POSTA_WEB: '/nessuna', POSTA_HOST_INTERNI: '1', POSTA_SVILUPPO: '1' };
    const uscito = (cmd: string, args: string[]) => new Promise<{ codice: number | null; testo: string }>((ok) => {
      let testo = '';
      const c = spawn(cmd, args, { env, stdio: ['ignore', 'pipe', 'pipe'] });
      for (const x of [c.stdout, c.stderr]) x.on('data', (d) => (testo += String(d)));
      c.on('exit', (codice) => ok({ codice, testo }));
    });
    expect((await uscito('tar', ['-C', `${T}/pacchetto`, '-czf', `${T}/posta-nuova.tgz`, '.'])).codice).toBe(0);
    await uscito('systemctl', ['start', 'posta']);
    expect(await finche(() => fetch(`http://127.0.0.1:${porta}/healthz`).then((r) => r.ok, () => false))).toBe(true);
    const esito = uscito('bash', [`${T}/dentro.sh`, '9.9.9']);
    await intanto(p);
    return {
      s, p, m, ...(await esito), web: () => fs.existsSync(`${T}/opt/posta/web/index.html`),
      fine: async () => { await uscito('systemctl', ['stop', 'posta']); s.chiudi(); await m.close(); fs.rmSync(T, { recursive: true, force: true }); },
    };
  }
  const fra = (secondi: number) => (p: Persona) => p.invia('Durante l\'aggiornamento', { sendAt: new Date(Date.now() + secondi * 1000).toISOString() });
  const inProva = (m: Motore) => fs.existsSync(path.join(m.dati, 'in-prova'));

  it('riuscito: in prova non spedisce e non accetta richieste, poi spedisce una volta', async () => {
    const r = await aggiorna(BUONA, fra(3), async (p) => {
      expect(await finche(() => inProva(p.m))).toBe(true);
      expect(await finche(async () => (await p.api('GET', '/api/me').catch(() => ({ status: 0 }))).status === 503)).toBe(true);
    });
    expect(r.testo).toMatch(/in funzione la 9\.9\.9/);
    expect(r.codice).toBe(0);
    expect(r.web()).toBe(true);
    expect(inProva(r.m)).toBe(false);
    expect(await finche(() => r.s.arrivati === 1)).toBe(true);
    await pausa(1000);
    expect(r.s.arrivati).toBe(1);
    expect(await r.p.uscita()).toEqual([]);
    await r.fine();
  });
  it('caduta mentre era in prova: non aveva spedito, quindi spedisce la versione di prima, una volta', async () => {
    const r = await aggiorna(cade('[ -e DATI/in-prova ]', 3), fra(3));
    expect(r.testo).toMatch(/tornata la versione di prima/);
    expect(r.codice).not.toBe(0);
    expect(r.web()).toBe(false);
    expect(await finche(() => r.s.arrivati === 1)).toBe(true);
    await pausa(1000);
    expect(r.s.arrivati).toBe(1);
    expect(await r.p.uscita()).toEqual([]);
    await r.fine();
  });
  it('caduta dopo la conferma: il messaggio già partito non riparte, e lo si dice', async () => {
    const r = await aggiorna(cade('[ -e DATI/in-prova ] && until [ ! -e DATI/in-prova ]; do sleep 0.1; done', 2), fra(3));
    expect(r.testo).toMatch(/tornata la versione di prima/);
    expect(r.s.arrivati).toBe(1);
    await pausa(1500);
    expect(r.s.arrivati).toBe(1);
    expect(await r.p.uscita()).toMatchObject([{ state: 'failed', error: expect.stringMatching(/aggiornamento di Posta è stato annullato.*guarda in Inviati/) }]);
    expect(fs.existsSync(path.join(r.m.dati, 'tornata-indietro'))).toBe(false);
    await r.fine();
  });
  it('un segno dimenticato non tiene ferma Posta', async () => {
    const m = new Motore();
    const f = path.join(m.dati, 'in-prova');
    fs.writeFileSync(f, '');
    fs.utimesSync(f, new Date(Date.now() - 3_600_000), new Date(Date.now() - 3_600_000));
    await m.avvia();
    expect((await m.inject({ method: 'GET', url: '/api/me' })).statusCode).toBe(401);
    expect(fs.existsSync(f)).toBe(false);
    await m.close();
  });
});
