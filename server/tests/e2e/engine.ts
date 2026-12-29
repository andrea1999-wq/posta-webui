import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { WebSocket } from 'ws';

/**
 * Starts the real program (POSTA_BIN variable) on a free port, with data in a temporary
 * folder, and offers the few functions the tests need.
 */
export const PIXEL = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGD4DwABBAEAwS2OUAAAAABJRU5ErkJggg==', 'base64');

export interface Spinta { subscription: { endpoint: string }; payload: Record<string, unknown> & { title: string; body: string; tag: string; url: string }; ttl: number; urgency: string }
export interface Richiesta { method: string; url: string; headers?: Record<string, string>; payload?: string | Buffer | undefined }

const portaLibera = () =>
  new Promise<number>((ok) => {
    const s = net.createServer().listen(0, '127.0.0.1', () => {
      const p = (s.address() as net.AddressInfo).port;
      s.close(() => ok(p));
    });
  });

export class Motore {
  /** In memory where possible: a busy disk can hold a single write for many seconds, and the tests that measure time would fail for no reason. */
  dati = fs.mkdtempSync(path.join(fs.existsSync('/dev/shm') ? '/dev/shm' : os.tmpdir(), 'posta-prova-'));
  chiave = crypto.randomBytes(48).toString('base64');
  immagini: string[] = [];
  spinte: Spinta[] = [];
  /** Unsubscribe requests received by the fake service. */
  disdette: { url: string; corpo: string; cookie: string | undefined }[] = [];
  diario = '';
  base = '';
  private processo: ChildProcess | null = null;
  private finto: http.Server | null = null;

  constructor(private readonly env: Record<string, string> = {}) {}

  async avvia() {
    if (!this.finto) {
      this.finto = http.createServer((req, res) => {
        const u = new URL(req.url!, 'http://x');
        if (u.pathname === '/immagini') {
          const target = new URL(u.searchParams.get('url')!);
          this.immagini.push(target.href);
          if (target.href === 'https://icons.duckduckgo.com/ip3/example.org.ico') {
            res.writeHead(200, { 'content-type': 'image/png' }).end(Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEElEQVR4nGNgaPj/H4xhDABS0gn5PEa22gAAAABJRU5ErkJggg==', 'base64'));
            return;
          }
          const ok = target.hostname === 'img.example.com';
          res.writeHead(ok ? 200 : 502, { 'content-type': 'image/png' }).end(ok ? PIXEL : '');
          return;
        }
        let b = '';
        req.on('data', (d) => (b += d)).on('end', () => {
          if (u.pathname === '/disdette') {
            const url = u.searchParams.get('url')!;
            this.disdette.push({ url, corpo: b, cookie: req.headers.cookie });
            res.writeHead(url.includes('rotta') ? 500 : 200).end();
            return;
          }
          this.spinte.push(JSON.parse(b) as Spinta);
          res.writeHead(201).end();
        });
      });
      await new Promise<void>((ok) => this.finto!.listen(0, '127.0.0.1', ok));
    }
    const f = `http://127.0.0.1:${(this.finto.address() as net.AddressInfo).port}`;
    const porta = await portaLibera();
    this.base = `http://localhost:${porta}`;
    this.processo = spawn(process.env.POSTA_BIN!, [], {
      env: {
        POSTA_ASCOLTO: `127.0.0.1:${porta}`, POSTA_INDIRIZZO: this.base, POSTA_CHIAVE: this.chiave, POSTA_DATI: this.dati, POSTA_WEB: '/nessuna', POSTA_HOST_INTERNI: '1',
        POSTA_SVILUPPO: '1', POSTA_PROVA_IMMAGINI: `${f}/immagini`, POSTA_PROVA_PUSH: `${f}/push`, POSTA_PROVA_DISDETTE: `${f}/disdette`, ...this.env,
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    for (const s of [this.processo.stdout!, this.processo.stderr!]) s.on('data', (d) => (this.diario += String(d)));
    // Creating the database waits for the disk: when it is busy, more than ten seconds.
    const entro = Date.now() + 60_000;
    for (;;) {
      if (await fetch(`http://127.0.0.1:${porta}/healthz`).then((r) => r.ok, () => false)) return;
      if (Date.now() > entro || this.processo.exitCode !== null) throw new Error(`il server non parte: ${this.diario}`);
      await new Promise((r) => setTimeout(r, 50));
    }
  }
  get pid() { return this.processo?.pid; }
  async ferma(segnale: NodeJS.Signals = 'SIGKILL') {
    const p = this.processo;
    this.processo = null;
    if (p && p.exitCode === null) {
      await new Promise((ok) => {
        p.once('exit', ok);
        p.kill(segnale);
      });
    }
  }
  /** A program command (`copia`, `verifica`, `ripristina`…) on the same data. */
  comando(args: string[], env: Record<string, string> = {}): { codice: number | null; testo: string } {
    const r = spawnSync(process.env.POSTA_BIN!, args, { env: { POSTA_CHIAVE: this.chiave, POSTA_DATI: this.dati, ...env }, encoding: 'utf8' });
    return { codice: r.status, testo: r.stdout + r.stderr };
  }
  /** Stops and deletes everything. */
  async close() {
    if (process.env.POSTA_DIARIO_PROVE) console.log(this.diario);
    await this.ferma();
    this.finto?.closeAllConnections();
    this.finto?.close();
    fs.rmSync(this.dati, { recursive: true, force: true });
  }
  async inject(r: Richiesta) {
    const res = await fetch(this.base.replace('localhost', '127.0.0.1') + r.url, { method: r.method, headers: r.headers, body: r.payload as BodyInit | undefined, redirect: 'manual' });
    const rawPayload = Buffer.from(await res.arrayBuffer());
    return { statusCode: res.status, headers: Object.fromEntries(res.headers) as Record<string, string>, cookies: res.headers.getSetCookie(), rawPayload, body: rawPayload.toString('utf8') };
  }
  async injectWS(url: string, o: { headers: Record<string, string> }): Promise<WebSocket> {
    const ws = new WebSocket(this.base.replace('http://localhost', 'ws://127.0.0.1') + url, { headers: o.headers });
    ws.on('error', () => {});
    // The first message can come together with the handshake: hold it until whoever called is listening.
    await new Promise<void>((ok) => ws.once('open', () => { ws.pause(); setImmediate(() => ws.resume()); ok(); }));
    return ws;
  }
  /** Cookie of a test user without password. */
  async entra(utente = 'prova') {
    const r = await this.inject({ method: 'GET', url: `/auth/dev-login?user=${utente}` });
    return r.cookies[0]!.split(';')[0]!;
  }
  /** Prepares the database with the server stopped. */
  scrivi(sql: string) {
    const db = new DatabaseSync(path.join(this.dati, 'posta.db'));
    try {
      db.exec(sql);
    } finally {
      db.close();
    }
  }
  /** Database rows, read from outside. */
  righe(sql: string, ...p: string[]): Record<string, unknown>[] {
    const db = new DatabaseSync(path.join(this.dati, 'posta.db'), { readOnly: true });
    try {
      return db.prepare(sql).all(...p) as Record<string, unknown>[];
    } finally {
      db.close();
    }
  }
}

/** Fake SMTP server: keeps count of who is there at once, and answers at the end of the message after a while. */
export async function smtpFinto(attesa: number, risposta = '250 preso', /** Declared when greeting. */ misura = 0) {
  const o = { arrivati: 0, insieme: 0, massimo: 0, chiudi: () => void s.close(), porta: 0 };
  const s = net.createServer((k) => {
    let dati = false;
    let coda = '';
    o.massimo = Math.max(o.massimo, ++o.insieme);
    k.on('error', () => {}).on('close', () => o.insieme--).write('220 finto\r\n');
    k.on('data', (b) => {
      const t = b.toString('latin1');
      if (dati) {
        // The end may arrive split.
        coda = (coda + t).slice(-5);
        if (coda !== '\r\n.\r\n') return;
        dati = false;
        o.arrivati++;
        return void setTimeout(() => k.writable && k.write(`${risposta}\r\n`), attesa);
      }
      for (const r of t.split('\r\n').filter(Boolean)) {
        if (/^DATA/i.test(r)) dati = true;
        k.write(/^EHLO/i.test(r) ? `250-finto\r\n${misura ? `250-SIZE ${misura}\r\n` : ''}250 AUTH PLAIN LOGIN\r\n` : /^AUTH/i.test(r) ? '235 ok\r\n' : dati ? '354 dimmi\r\n' : '250 ok\r\n');
      }
    });
  });
  await new Promise<void>((ok) => s.listen(0, '127.0.0.1', ok));
  o.porta = (s.address() as net.AddressInfo).port;
  return o;
}
