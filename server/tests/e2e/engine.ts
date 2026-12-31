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
export const PIXEL = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGD4DwABBAEAwS2OUAAAAABJRU5ErkJggg==',
  'base64',
);

export interface PushMessage {
  subscription: { endpoint: string };
  payload: Record<string, unknown> & { title: string; body: string; tag: string; url: string };
  ttl: number;
  urgency: string;
}
export interface Request {
  method: string;
  url: string;
  headers?: Record<string, string>;
  payload?: string | Buffer | undefined;
}

const freePort = () =>
  new Promise<number>((ok) => {
    const s = net.createServer().listen(0, '127.0.0.1', () => {
      const p = (s.address() as net.AddressInfo).port;
      s.close(() => ok(p));
    });
  });

export class Engine {
  /** In memory where possible: a busy disk can hold a single write for many seconds, and the tests that measure time would fail for no reason. */
  data = fs.mkdtempSync(path.join(fs.existsSync('/dev/shm') ? '/dev/shm' : os.tmpdir(), 'posta-prova-'));
  key = crypto.randomBytes(48).toString('base64');
  images: string[] = [];
  pushes: PushMessage[] = [];
  /** Unsubscribe requests received by the fake service. */
  unsubscriptions: { url: string; body: string; cookie: string | undefined }[] = [];
  journal = '';
  base = '';
  private processOf: ChildProcess | null = null;
  private fake: http.Server | null = null;

  constructor(private readonly env: Record<string, string> = {}) {}

  async startUp() {
    if (!this.fake) {
      this.fake = http.createServer((req, res) => {
        const u = new URL(req.url!, 'http://x');
        if (u.pathname === '/immagini') {
          const target = new URL(u.searchParams.get('url')!);
          this.images.push(target.href);
          if (target.href === 'https://icons.duckduckgo.com/ip3/example.org.ico') {
            res
              .writeHead(200, { 'content-type': 'image/png' })
              .end(
                Buffer.from(
                  'iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEElEQVR4nGNgaPj/H4xhDABS0gn5PEa22gAAAABJRU5ErkJggg==',
                  'base64',
                ),
              );
            return;
          }
          const ok = target.hostname === 'img.example.com';
          res.writeHead(ok ? 200 : 502, { 'content-type': 'image/png' }).end(ok ? PIXEL : '');
          return;
        }
        let b = '';
        req
          .on('data', (d) => (b += d))
          .on('end', () => {
            if (u.pathname === '/disdette') {
              const url = u.searchParams.get('url')!;
              this.unsubscriptions.push({ url, body: b, cookie: req.headers.cookie });
              res.writeHead(url.includes('rotta') ? 500 : 200).end();
              return;
            }
            this.pushes.push(JSON.parse(b) as PushMessage);
            res.writeHead(201).end();
          });
      });
      await new Promise<void>((ok) => this.fake!.listen(0, '127.0.0.1', ok));
    }
    const f = `http://127.0.0.1:${(this.fake.address() as net.AddressInfo).port}`;
    const port = await freePort();
    this.base = `http://localhost:${port}`;
    this.processOf = spawn(process.env.POSTA_BIN!, [], {
      env: {
        POSTA_ASCOLTO: `127.0.0.1:${port}`,
        POSTA_INDIRIZZO: this.base,
        POSTA_CHIAVE: this.key,
        POSTA_DATI: this.data,
        POSTA_WEB: '/nessuna',
        POSTA_HOST_INTERNI: '1',
        POSTA_SVILUPPO: '1',
        POSTA_PROVA_IMMAGINI: `${f}/immagini`,
        POSTA_PROVA_PUSH: `${f}/push`,
        POSTA_PROVA_DISDETTE: `${f}/disdette`,
        ...this.env,
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    for (const s of [this.processOf.stdout!, this.processOf.stderr!]) s.on('data', (d) => (this.journal += String(d)));
    // Creating the database waits for the disk: when it is busy, more than ten seconds.
    const within = Date.now() + 60_000;
    for (;;) {
      if (
        await fetch(`http://127.0.0.1:${port}/healthz`).then(
          (r) => r.ok,
          () => false,
        )
      )
        return;
      if (Date.now() > within || this.processOf.exitCode !== null)
        throw new Error(`il server non parte: ${this.journal}`);
      await new Promise((r) => setTimeout(r, 50));
    }
  }
  get pid() {
    return this.processOf?.pid;
  }
  async stop(signal: NodeJS.Signals = 'SIGKILL') {
    const p = this.processOf;
    this.processOf = null;
    if (p && p.exitCode === null) {
      await new Promise((ok) => {
        p.once('exit', ok);
        p.kill(signal);
      });
    }
  }
  /** A program command (`copia`, `verifica`, `ripristina`…) on the same data. */
  command(args: string[], env: Record<string, string> = {}): { code: number | null; text: string } {
    const r = spawnSync(process.env.POSTA_BIN!, args, {
      env: { POSTA_CHIAVE: this.key, POSTA_DATI: this.data, ...env },
      encoding: 'utf8',
    });
    return { code: r.status, text: r.stdout + r.stderr };
  }
  /** Stops and deletes everything. */
  async close() {
    if (process.env.POSTA_DIARIO_PROVE) console.log(this.journal);
    await this.stop();
    this.fake?.closeAllConnections();
    this.fake?.close();
    fs.rmSync(this.data, { recursive: true, force: true });
  }
  async inject(r: Request) {
    const res = await fetch(this.base.replace('localhost', '127.0.0.1') + r.url, {
      method: r.method,
      headers: r.headers,
      body: r.payload as BodyInit | undefined,
      redirect: 'manual',
    });
    const rawPayload = Buffer.from(await res.arrayBuffer());
    return {
      statusCode: res.status,
      headers: Object.fromEntries(res.headers) as Record<string, string>,
      cookies: res.headers.getSetCookie(),
      rawPayload,
      body: rawPayload.toString('utf8'),
    };
  }
  async injectWS(url: string, o: { headers: Record<string, string> }): Promise<WebSocket> {
    const ws = new WebSocket(this.base.replace('http://localhost', 'ws://127.0.0.1') + url, { headers: o.headers });
    ws.on('error', () => {});
    // The first message can come together with the handshake: hold it until whoever called is listening.
    await new Promise<void>((ok) =>
      ws.once('open', () => {
        ws.pause();
        setImmediate(() => ws.resume());
        ok();
      }),
    );
    return ws;
  }
  /** Cookie of a test user without password. */
  async enter(user = 'prova') {
    const r = await this.inject({ method: 'GET', url: `/auth/dev-login?user=${user}` });
    return r.cookies[0]!.split(';')[0]!;
  }
  /** Prepares the database with the server stopped. */
  write(sql: string) {
    const db = new DatabaseSync(path.join(this.data, 'posta.db'));
    try {
      db.exec(sql);
    } finally {
      db.close();
    }
  }
  /** Database rows, read from outside. */
  rows(sql: string, ...p: string[]): Record<string, unknown>[] {
    const db = new DatabaseSync(path.join(this.data, 'posta.db'), { readOnly: true });
    try {
      return db.prepare(sql).all(...p) as Record<string, unknown>[];
    } finally {
      db.close();
    }
  }
}

/** Fake SMTP server: keeps count of who is there at once, and answers at the end of the message after a while. */
export async function fakeSmtp(wait: number, answer = '250 preso', /** Declared when greeting. */ size = 0) {
  const o = { arrived: 0, together: 0, maximum: 0, close: () => void s.close(), port: 0 };
  const s = net.createServer((k) => {
    let data = false;
    let queue = '';
    o.maximum = Math.max(o.maximum, ++o.together);
    k.on('error', () => {})
      .on('close', () => o.together--)
      .write('220 finto\r\n');
    k.on('data', (b) => {
      const t = b.toString('latin1');
      if (data) {
        // The end may arrive split.
        queue = (queue + t).slice(-5);
        if (queue !== '\r\n.\r\n') return;
        data = false;
        o.arrived++;
        return void setTimeout(() => k.writable && k.write(`${answer}\r\n`), wait);
      }
      for (const r of t.split('\r\n').filter(Boolean)) {
        if (/^DATA/i.test(r)) data = true;
        k.write(
          /^EHLO/i.test(r)
            ? `250-finto\r\n${size ? `250-SIZE ${size}\r\n` : ''}250 AUTH PLAIN LOGIN\r\n`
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
  o.port = (s.address() as net.AddressInfo).port;
  return o;
}
