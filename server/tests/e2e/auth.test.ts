import crypto from 'node:crypto';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { Engine } from './engine.js';

/** Sign-in, second factor, devices: everything standing between the mail and the Internet. */
const PW = 'cavallo batteria graffetta';
let ctx: Engine;

type R = {
  status: number;
  json: Record<string, unknown> & { error?: string };
  cookie: string;
  headers: Record<string, string>;
  set: string;
};
async function api(
  method: string,
  url: string,
  body?: unknown,
  cookie = '',
  extra: Record<string, string> = {},
): Promise<R> {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie, 'x-posta': '1', 'content-type': 'application/json', ...extra },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return {
    status: r.statusCode,
    json: r.body ? JSON.parse(r.body) : {},
    set: r.cookies[0] ?? '',
    cookie: r.cookies[0]?.split(';')[0] ?? '',
    headers: r.headers,
  };
}
function totp(secret: string, step = 0) {
  let bit = '';
  for (const c of secret) bit += 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(c).toString(2).padStart(5, '0');
  const k = Buffer.from(bit.match(/.{8}/g)!.map((b) => parseInt(b, 2)));
  const m = Buffer.alloc(8);
  m.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000) + step));
  const h = crypto.createHmac('sha1', k).update(m).digest();
  return String((h.readUInt32BE(h[19]! & 15) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}

/** A fake device creating and using passkeys as a phone would. */
class Device {
  id = crypto.randomBytes(32);
  k: crypto.KeyPairKeyObjectResult;
  count = 0;
  constructor(readonly alg = -7) {
    this.k =
      alg === -7
        ? crypto.generateKeyPairSync('ec', { namedCurve: 'P-256' })
        : crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
  }
  private data(o: { site?: string; marks?: number }, other = Buffer.alloc(0)) {
    const n = Buffer.alloc(4);
    n.writeUInt32BE(this.count);
    return Buffer.concat([
      crypto
        .createHash('sha256')
        .update(o.site ?? 'localhost')
        .digest(),
      Buffer.from([o.marks ?? (other.length ? 0x45 : 5)]),
      n,
      other,
    ]);
  }
  private client(type: string, challenge: string, o: { origin?: string; elsewhere?: boolean }) {
    return Buffer.from(
      JSON.stringify({ type, challenge, origin: o.origin ?? ctx.base, crossOrigin: o.elsewhere ?? false }),
    );
  }
  create(
    challenge: string,
    o: { origin?: string; site?: string; marks?: number; elsewhere?: boolean; id?: Buffer } = {},
  ) {
    const l = Buffer.alloc(2);
    l.writeUInt16BE(this.id.length);
    return {
      name: 'Telefono',
      id: (o.id ?? this.id).toString('base64url'),
      clientData: this.client('webauthn.create', challenge, o).toString('base64url'),
      authenticatorData: this.data(o, Buffer.concat([Buffer.alloc(16), l, this.id, Buffer.from([0xa0])])).toString(
        'base64url',
      ),
      publicKey: this.k.publicKey.export({ type: 'spki', format: 'der' }).toString('base64url'),
      alg: this.alg,
    };
  }
  signature(
    challenge: string,
    o: { origin?: string; site?: string; marks?: number; elsewhere?: boolean; kind?: string; user?: string } = {},
  ) {
    const [c, a] = [this.client(o.kind ?? 'webauthn.get', challenge, o), this.data(o)];
    const s = crypto.sign(
      'sha256',
      Buffer.concat([a, crypto.createHash('sha256').update(c).digest()]),
      this.k.privateKey,
    );
    return {
      id: this.id.toString('base64url'),
      clientData: c.toString('base64url'),
      authenticatorData: a.toString('base64url'),
      signature: s.toString('base64url'),
      userHandle: o.user ? Buffer.from(o.user).toString('base64url') : null,
    };
  }
}

describe('server pronto per Internet', () => {
  beforeAll(async () => {
    ctx = new Engine({ POSTA_DEVELOPMENT: '0', POSTA_REGISTRATION: 'first', POSTA_PROXY: '1' });
    await ctx.startUp();
  });
  afterAll(() => ctx.close());

  it('il primo utente si crea solo con il codice scritto nel registro del server, poi la registrazione è chiusa', async () => {
    expect((await api('GET', '/auth/methods')).json).toMatchObject({
      registration: true,
      registrationCode: true,
      dev: false,
    });
    expect((await api('POST', '/auth/password/register', { username: 'intruso', password: PW })).status).toBe(403);
    expect(
      (await api('POST', '/auth/password/register', { username: 'intruso', password: PW, code: 'x' })).status,
    ).toBe(403);
    const code = /primo utente: (\S+)/.exec(ctx.journal)![1]!;
    expect((await api('POST', '/auth/password/register', { username: 'anna', password: 'corta', code })).status).toBe(
      400,
    );
    const r = await api('POST', '/auth/password/register', { username: 'Anna', password: PW, code });
    expect(r.status).toBe(200);
    expect(r.set).toMatch(/HttpOnly/);
    expect(r.set).toMatch(/SameSite=Lax/);
    expect((await api('GET', '/auth/methods')).json).toMatchObject({ registration: false });
    expect((await api('POST', '/auth/password/register', { username: 'altro', password: PW, code })).status).toBe(403);
  });
  it("fuori dallo sviluppo non esiste l'accesso senza password", async () => {
    expect((await ctx.inject({ method: 'GET', url: '/auth/dev-login' })).statusCode).toBe(404);
  });
  it("chiede l'accesso e l'intestazione anti-CSRF ovunque", async () => {
    const { cookie } = await api('POST', '/auth/password/login', { username: 'anna', password: PW });
    for (const [m, u] of [
      ['GET', '/api/me'],
      ['GET', '/api/accounts'],
      ['GET', '/api/folders'],
      ['GET', '/api/messages'],
      ['GET', '/api/outbox'],
      ['GET', '/api/sessions'],
      ['GET', '/api/security-events'],
      ['GET', '/api/2fa'],
      ['GET', '/api/push'],
      ['GET', '/api/recipients'],
      ['GET', '/api/avatar?email=a@b.it'],
      ['GET', '/api/image-domains'],
      ['POST', '/api/send'],
      ['POST', '/api/drafts'],
      ['POST', '/api/messages/actions'],
      ['POST', '/api/outbox/x/cancel'],
      ['DELETE', '/api/outbox/x'],
      ['PUT', '/api/password'],
      ['POST', '/api/accounts/test'],
      ['POST', '/api/categories'],
      ['POST', '/api/2fa/disable'],
      ['DELETE', '/api/sessions/x'],
      ['GET', '/api/calendars'],
      ['PUT', '/api/calendars/x'],
      ['POST', '/api/calendar-sources'],
      ['DELETE', '/api/calendar-sources/x'],
      ['POST', '/api/calendar-sources/x/refresh'],
      ['GET', '/api/events?from=a&to=b'],
      ['POST', '/api/events'],
      ['PUT', '/api/events'],
      ['POST', '/api/events/delete'],
      ['GET', '/api/assistants'],
      ['POST', '/api/assistants'],
      ['DELETE', '/api/assistants/x'],
      ...(['google', 'microsoft'].flatMap((c) => [
        ['POST', `/api/oauth/${c}/start`],
        ['GET', `/api/oauth/${c}/start/x`],
      ]) as [string, string][]),
      ['GET', '/api/passkeys'],
      ['POST', '/api/passkeys'],
      ['POST', '/api/passkeys/start'],
      ['DELETE', '/api/passkeys/x'],
      ['POST', '/auth/app/code'],
      ['POST', '/api/message/check'],
      ['POST', '/api/message/check/wrong'],
      ['GET', '/api/autosaves'],
      ['GET', '/api/autosaves/x'],
      ['PUT', '/api/autosaves/x'],
      ['DELETE', '/api/autosaves/x'],
    ] as const) {
      expect((await api(m, u, m === 'GET' ? undefined : {})).status, `${m} ${u}`).toBe(401);
      if (m !== 'GET')
        expect(
          (
            await ctx.inject({
              method: m,
              url: u,
              headers: { cookie, 'content-type': 'application/json' },
              payload: '{}',
            })
          ).statusCode,
          `${m} ${u}`,
        ).toBe(403);
    }
    for (const u of [
      '/auth/password/login',
      '/auth/password/register',
      '/auth/logout',
      '/auth/passkey/start',
      '/auth/passkey/login',
      '/auth/app/token',
    ]) {
      expect(
        (await ctx.inject({ method: 'POST', url: u, headers: { 'content-type': 'application/json' }, payload: '{}' }))
          .statusCode,
        u,
      ).toBe(403);
    }
  });
  it('manda le intestazioni di sicurezza anche sugli errori', async () => {
    for (const u of ['/api/me', '/api/niente', '/altro', '/healthz']) {
      const r = await ctx.inject({ method: 'GET', url: u });
      expect(r.headers['content-security-policy'], u).toContain("default-src 'self'");
      expect(r.headers, u).toMatchObject({
        'x-content-type-options': 'nosniff',
        'x-frame-options': 'DENY',
        'referrer-policy': 'no-referrer',
      });
    }
    expect((await ctx.inject({ method: 'GET', url: '/api/me' })).headers['cache-control']).toBe('private, no-store');
  });
  it('rifiuta cookie inventati o modificati', async () => {
    const { cookie } = await api('POST', '/auth/password/login', { username: 'anna', password: PW });
    expect((await api('GET', '/api/me', undefined, cookie)).status).toBe(200);
    expect(
      (await api('GET', '/api/me', undefined, `${cookie.slice(0, -1)}${cookie.endsWith('A') ? 'B' : 'A'}`)).status,
    ).toBe(401);
    expect((await api('GET', '/api/me', undefined, 'posta=')).status).toBe(401);
  });
  it('nel database non finiscono né password né gettoni in chiaro', async () => {
    const { cookie } = await api('POST', '/auth/password/login', { username: 'anna', password: PW });
    const everything = JSON.stringify([
      ctx.rows('SELECT * FROM users'),
      ctx.rows('SELECT hex(token_hash) h, * FROM sessions'),
    ]);
    expect(everything).not.toContain(PW);
    expect(everything).not.toContain(cookie.split('=')[1]);
  });

  let secret = '';
  let recovery: string[] = [];
  it('doppio fattore: attivazione con codice, altre sessioni chiuse, accesso solo con il codice', async () => {
    const old = (await api('POST', '/auth/password/login', { username: 'anna', password: PW })).cookie;
    const { cookie } = await api('POST', '/auth/password/login', { username: 'anna', password: PW });
    expect((await api('POST', '/api/2fa/setup', { password: 'sbagliata' }, cookie)).status).toBe(403);
    const s = await api('POST', '/api/2fa/setup', { password: PW }, cookie);
    secret = s.json.secret as string;
    expect(s.json.qr).toMatch(/^data:image\/svg\+xml;base64,/);
    // Until confirmed with a code, nothing changes.
    expect((await api('POST', '/auth/password/login', { username: 'anna', password: PW })).status).toBe(200);
    expect((await api('POST', '/api/2fa/enable', { code: '000000' }, cookie)).status).toBe(400);
    const appCode = totp(secret, -1);
    const e = await api('POST', '/api/2fa/enable', { code: appCode }, cookie);
    expect(e.status).toBe(200);
    recovery = e.json.recoveryCodes as string[];
    expect(recovery).toHaveLength(10);
    expect((await api('GET', '/api/me', undefined, old)).status).toBe(401);
    expect((await api('GET', '/api/me', undefined, cookie)).status).toBe(200);

    const without = await api('POST', '/auth/password/login', { username: 'anna', password: PW });
    expect([without.status, without.json.totpRequired, without.cookie]).toEqual([401, true, '']);
    // The wrong password doesn't reveal that a second factor exists.
    expect(
      (await api('POST', '/auth/password/login', { username: 'anna', password: 'sbagliata' })).json.totpRequired,
    ).toBeUndefined();
    // The code used to turn it on isn't valid a second time.
    expect((await api('POST', '/auth/password/login', { username: 'anna', password: PW, code: appCode })).status).toBe(
      401,
    );
    const created = totp(secret);
    expect((await api('POST', '/auth/password/login', { username: 'anna', password: PW, code: created })).status).toBe(
      200,
    );
    expect((await api('POST', '/auth/password/login', { username: 'anna', password: PW, code: created })).status).toBe(
      401,
    );
  });
  it('i codici di recupero valgono una volta sola', async () => {
    const r = await api('POST', '/auth/password/login', {
      username: 'anna',
      password: PW,
      code: recovery[0]!.toUpperCase(),
    });
    expect(r.status).toBe(200);
    expect((await api('GET', '/api/2fa', undefined, r.cookie)).json).toEqual({ enabled: true, recoveryCodes: 9 });
    expect(
      (await api('POST', '/auth/password/login', { username: 'anna', password: PW, code: recovery[0] })).status,
    ).toBe(401);
    expect(JSON.stringify(ctx.rows('SELECT hex(hash) h FROM recovery_codes'))).not.toContain(
      recovery[1]!.replaceAll('-', '').toUpperCase(),
    );
  });
  it('un dispositivo revocato è fuori subito, anche dal canale in tempo reale', async () => {
    const a = (
      await api('POST', '/auth/password/login', { username: 'anna', password: PW, code: recovery[1] }, '', {
        'user-agent': 'Telefono perso',
      })
    ).cookie;
    const b = (await api('POST', '/auth/password/login', { username: 'anna', password: PW, code: recovery[2] })).cookie;
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie: a, origin: ctx.base } });
    const closed = new Promise<number>((ok) => ws.on('close', (c) => ok(c)));
    const l = (await api('GET', '/api/sessions', undefined, b)).json as unknown as {
      id: string;
      userAgent: string;
      current: boolean;
    }[];
    expect(l.filter((s) => s.current)).toHaveLength(1);
    const lost = l.find((s) => s.userAgent === 'Telefono perso')!;
    expect((await api('DELETE', `/api/sessions/${lost.id}`, undefined, b)).status).toBe(200);
    expect(await closed).toBe(4401);
    expect((await api('GET', '/api/me', undefined, a)).status).toBe(401);
    expect((await api('POST', '/api/sessions/revoke-others', {}, b)).status).toBe(200);
    expect(((await api('GET', '/api/sessions', undefined, b)).json as unknown as unknown[]).length).toBe(1);
    expect((await api('POST', '/auth/logout', undefined, b)).status).toBe(200);
    expect((await api('GET', '/api/me', undefined, b)).status).toBe(401);
  });
  it('si disattiva solo con password e codice', async () => {
    const { cookie } = await api('POST', '/auth/password/login', { username: 'anna', password: PW, code: recovery[3] });
    expect((await api('POST', '/api/2fa/disable', { password: PW, code: '000000' }, cookie)).status).toBe(403);
    // A passkey replaces the two steps: the password alone isn't enough to create one.
    expect((await api('POST', '/api/passkeys/start', { password: PW }, cookie)).status).toBe(403);
    expect((await api('POST', '/api/passkeys/start', { password: PW, code: '000000' }, cookie)).status).toBe(403);
    expect((await api('POST', '/api/passkeys/start', { password: PW, code: recovery[5] }, cookie)).status).toBe(200);
    expect((await api('POST', '/api/2fa/disable', { password: 'no', code: recovery[4] }, cookie)).status).toBe(403);
    expect((await api('POST', '/api/2fa/disable', { password: PW, code: recovery[4] }, cookie)).status).toBe(200);
    expect((await api('POST', '/auth/password/login', { username: 'anna', password: PW })).status).toBe(200);
  });
  it("l'app entra dal browser solo con il suo segreto, una volta e se chi l'ha collegata è ancora dentro", async () => {
    const fromElsewhere = { 'x-forwarded-for': '192.0.2.78' };
    const { cookie } = await api('POST', '/auth/password/login', { username: 'anna', password: PW });
    const verifier = crypto.randomBytes(32).toString('base64url');
    const challenge = crypto.createHash('sha256').update(verifier).digest('base64url');
    const appCode = async (c = cookie) => (await api('POST', '/auth/app/code', { challenge }, c)).json.code as string;
    const enter = (code: string, v = verifier) =>
      api('POST', '/auth/app/token', { code, verifier: v }, '', fromElsewhere);
    for (const c of ['', 'corta', 'https://ladro.example.com'])
      expect((await api('POST', '/auth/app/code', { challenge: c }, cookie)).status, c).toBe(400);
    const code = await appCode();
    expect((await enter(code, 'altro segreto')).status).toBe(401);
    expect((await enter(code, challenge)).status, "l'impronta non è il segreto").toBe(401);
    expect((await enter(code.slice(0, -4) + 'AAAA')).status, 'codice ritoccato').toBe(401);
    const r = await enter(code);
    expect(r.status).toBe(200);
    expect(r.set).toMatch(/HttpOnly/);
    expect((await api('GET', '/api/me', undefined, r.cookie)).json.name).toBe('anna');
    expect((await enter(code)).status, 'due volte').toBe(401);
    // Whoever requested it signs out: the code not yet used is no longer valid.
    const other = await appCode();
    await api('POST', '/auth/logout', undefined, cookie);
    expect((await enter(other)).status).toBe(401);
  });
  it('passkey: si crea con la password, si entra senza, e non si lascia ingannare', async () => {
    const { cookie } = await api('POST', '/auth/password/login', { username: 'anna', password: PW });
    const fromElsewhere = { 'x-forwarded-for': '192.0.2.77' };
    const challenge = async () => (await api('POST', '/auth/passkey/start')).json.challenge as string;
    const latest = async () =>
      (await api('POST', '/api/passkeys/start', { password: PW }, cookie)).json.challenge as string;
    const enter = (p: unknown) => api('POST', '/auth/passkey/login', p, '', fromElsewhere);
    expect((await api('GET', '/auth/methods')).json.passkey).toBe(false);
    expect((await api('POST', '/api/passkeys/start', { password: 'no' }, cookie)).status).toBe(403);
    const [tel, pc] = [new Device(), new Device(-257)];
    // Creation: wrong purpose, site, origin, key or verification.
    expect((await api('POST', '/api/passkeys', tel.create(await challenge()), cookie)).status).toBe(400);
    for (const o of [
      { origin: 'https://ladro.example.com' },
      { site: 'ladro.example.com' },
      { marks: 0x41 },
      { elsewhere: true },
      { id: crypto.randomBytes(32) },
    ])
      expect(
        (await api('POST', '/api/passkeys', tel.create(await latest(), o), cookie)).status,
        JSON.stringify(o),
      ).toBe(400);
    for (const d of [tel, pc]) {
      const p = d.create(await latest());
      expect((await api('POST', '/api/passkeys', p, cookie)).status).toBe(200);
      expect((await api('POST', '/api/passkeys', p, cookie)).status, 'la stessa sfida due volte').toBe(400);
    }
    expect((await api('POST', '/api/passkeys', tel.create(await latest()), cookie)).status).toBe(409);
    expect((await api('GET', '/auth/methods')).json.passkey).toBe(true);
    // Accesso
    const id = (await api('GET', '/api/me', undefined, cookie)).json.id as string;
    for (const d of [tel, pc]) {
      const p = d.signature(await challenge(), { user: id });
      const r = await enter(p);
      expect(r.status).toBe(200);
      expect((await api('GET', '/api/me', undefined, r.cookie)).json.name).toBe('anna');
      expect((await enter(p)).status, 'la stessa firma due volte').toBe(401);
    }
    for (const o of [
      { origin: 'https://ladro.example.com' },
      { site: 'ladro.example.com' },
      { marks: 1 },
      { marks: 4 },
      { elsewhere: true },
      { kind: 'webauthn.create' },
      { user: 'altro' },
    ])
      expect((await enter(tel.signature(await challenge(), o))).status, JSON.stringify(o)).toBe(401);
    expect((await enter(tel.signature(await latest()))).status, 'sfida di creazione').toBe(401);
    expect((await enter(tel.signature('AAAA'))).status, 'sfida inventata').toBe(401);
    expect((await enter(new Device().signature(await challenge()))).status, 'mai vista').toBe(401);
    expect(
      (await enter({ ...pc.signature(await challenge()), id: tel.id.toString('base64url') })).status,
      'firma di un altro',
    ).toBe(401);
    // The counter goes back: the key was copied.
    tel.count = 5;
    expect((await enter(tel.signature(await challenge()))).status).toBe(200);
    expect((await enter(tel.signature(await challenge()))).status).toBe(401);
    tel.count = 6;
    expect((await enter(tel.signature(await challenge()))).status).toBe(200);
    // Once removed, it's no longer valid. Changing password removes them all.
    const l = (await api('GET', '/api/passkeys', undefined, cookie)).json as unknown as {
      available: boolean;
      passkeys: { id: string; lastUsed: string | null }[];
    };
    expect(l.available && l.passkeys.every((p) => p.lastUsed)).toBe(true);
    expect((await api('DELETE', `/api/passkeys/${tel.id.toString('base64url')}`, undefined, cookie)).status).toBe(200);
    tel.count = 7;
    expect((await enter(tel.signature(await challenge()))).status).toBe(401);
    expect((await api('PUT', '/api/password', { current: PW, next: `${PW}?` }, cookie)).status).toBe(200);
    expect((await enter(pc.signature(await challenge()))).status).toBe(401);
    expect((await api('GET', '/auth/methods')).json.passkey).toBe(false);
    expect((await api('PUT', '/api/password', { current: `${PW}?`, next: PW }, cookie)).status).toBe(200);
  });
  it('cambiando password si chiudono gli altri dispositivi', async () => {
    const a = (await api('POST', '/auth/password/login', { username: 'anna', password: PW })).cookie;
    const b = (await api('POST', '/auth/password/login', { username: 'anna', password: PW })).cookie;
    expect((await api('PUT', '/api/password', { current: 'no', next: `${PW}!` }, b)).status).toBe(403);
    expect((await api('PUT', '/api/password', { current: PW, next: `${PW}!` }, b)).status).toBe(200);
    expect((await api('GET', '/api/me', undefined, a)).status).toBe(401);
    expect((await api('PUT', '/api/password', { current: `${PW}!`, next: PW }, b)).status).toBe(200);
  });
  it('blocca chi prova a indovinare, senza chiudere fuori il proprietario e senza farsi ingannare da X-Forwarded-For', async () => {
    const from = (ip: string, password: string) =>
      api('POST', '/auth/password/login', { username: 'anna', password }, '', { 'x-forwarded-for': ip });
    // The attacker changes the part they can make up; the proxy writes the last one.
    const outcomes = [];
    for (let i = 0; i < 12; i++) outcomes.push((await from(`1.2.3.${i}, 203.0.113.9`, 'sbagliata')).status);
    expect(outcomes.slice(0, 10).every((s) => s === 401)).toBe(true);
    expect(outcomes.slice(10)).toEqual([429, 429]);
    expect((await from('203.0.113.9', PW)).status).toBe(429);
    expect((await from('198.51.100.7', PW)).status).toBe(200);
  });
  it('tempi simili per utenti esistenti e inesistenti', async () => {
    const t = async (username: string) => {
      const i = performance.now();
      await api('POST', '/auth/password/login', { username, password: 'sbagliata' }, '', {
        'x-forwarded-for': `192.0.2.${username.length}`,
      });
      return performance.now() - i;
    };
    const [a, b] = [Math.min(await t('anna'), await t('anna')), Math.min(await t('nessuno'), await t('nessuno'))];
    expect(Math.abs(a - b)).toBeLessThan(Math.max(a, b) * 0.5);
  });
});

describe('attività e avvisi', () => {
  type Event = { id: number; at: string; kind: string; failed: boolean; ip: string; userAgent: string; detail: string };
  const events = async (cookie: string) =>
    (await api('GET', '/api/security-events', undefined, cookie)).json as unknown as Event[];
  const waitUntil = async (ok: () => Promise<boolean> | boolean) => {
    for (let i = 0; i < 100; i++) {
      if (await ok()) return;
      await new Promise((r) => setTimeout(r, 50));
    }
    throw new Error('non è successo');
  };
  const titles = () => ctx.pushes.map((s) => JSON.stringify(s));
  // In development, because only there notifications go to the fake service.
  beforeAll(async () => {
    ctx = new Engine({ POSTA_REGISTRATION: 'open', POSTA_PROXY: '1' });
    await ctx.startUp();
  });
  afterAll(() => ctx.close());

  it('rifiuta le password che si provano per prime', async () => {
    for (const password of ['Password1234', '123456789012', 'aaaaaaaaaaaa', 'bruno-1985-bruno'])
      expect((await api('POST', '/auth/password/register', { username: 'bruno', password })).status, password).toBe(
        400,
      );
  });
  const k = crypto.createECDH('prime256v1');
  k.generateKeys();
  const subscription = {
    endpoint: 'https://fcm.googleapis.com/fcm/send/bruno',
    keys: { p256dh: k.getPublicKey().toString('base64url'), auth: crypto.randomBytes(16).toString('base64url') },
  };
  it('ognuno vede i propri accessi, riusciti e no, e riceve un avviso di quelli nuovi', async () => {
    const { cookie } = await api('POST', '/auth/password/register', { username: 'bruno', password: PW }, '', {
      'x-forwarded-for': '192.0.2.10',
    });
    const other = (await api('POST', '/auth/password/register', { username: 'carla', password: PW })).cookie;
    expect((await api('POST', '/api/push/subscriptions', subscription, cookie)).status).toBe(200);
    const from = {
      'x-forwarded-for': '203.0.113.7',
      'user-agent': 'Mozilla/5.0 (Windows NT 10.0) Chrome/140.0 Safari/537.36',
    };
    expect(
      (await api('POST', '/auth/password/login', { username: 'bruno', password: 'sbagliata' }, '', from)).status,
    ).toBe(401);
    expect(ctx.pushes).toHaveLength(0);
    expect((await api('POST', '/auth/password/login', { username: 'bruno', password: PW }, '', from)).status).toBe(200);
    await waitUntil(async () => (await events(cookie)).length === 3);
    const l = await events(cookie);
    expect(l.map((e) => [e.kind, e.failed, e.ip]).sort()).toEqual([
      ['login', false, '203.0.113.7'],
      ['registered', false, '192.0.2.10'],
      ['wrong-password', true, '203.0.113.7'],
    ]);
    expect(JSON.stringify(ctx.rows('SELECT * FROM security_events'))).not.toContain('sbagliata');
    await waitUntil(() => ctx.pushes.length === 1);
    expect(ctx.pushes[0]!.payload).toMatchObject({
      title: 'Nuovo accesso a Posta',
      body: expect.stringContaining('Chrome su Windows · 203.0.113.7'),
    });
    expect((await events(other)).map((e) => e.kind)).toEqual(['registered']);
    expect((await api('GET', '/api/security-events')).status).toBe(401);
  });
  it('avvisa chi ha il secondo fattore se qualcuno ha indovinato la password', async () => {
    ctx.pushes.length = 0;
    const { cookie } = await api('POST', '/auth/password/login', { username: 'bruno', password: PW });
    await waitUntil(() => ctx.pushes.length === 1);
    const { json } = await api('POST', '/api/2fa/setup', { password: PW }, cookie);
    expect((await api('POST', '/api/2fa/enable', { code: totp(json.secret as string, -1) }, cookie)).status).toBe(200);
    // The device with notifications was disconnected, but still gets the alert: it may not have been the owner.
    await waitUntil(() => titles().some((t) => t.includes('Verifica in due passaggi attivata')));
    expect((await api('POST', '/api/push/subscriptions', subscription, cookie)).status).toBe(200);
    // Typos happen: the alert comes at the third.
    for (let i = 0; i < 3; i++)
      expect(
        (
          await api('POST', '/auth/password/login', { username: 'bruno', password: PW, code: '000000' }, '', {
            'x-forwarded-for': '203.0.113.8',
          })
        ).status,
      ).toBe(401);
    await waitUntil(() => titles().some((t) => t.includes('Qualcuno conosce la tua password')));
    expect(titles().filter((t) => t.includes('Qualcuno conosce'))).toHaveLength(1);
    const otherDevice = (
      await api('POST', '/auth/password/login', { username: 'bruno', password: PW, code: totp(json.secret as string) })
    ).cookie;
    expect((await api('PUT', '/api/password', { current: PW, next: `${PW}!` }, otherDevice)).status).toBe(200);
    await waitUntil(() => titles().some((t) => t.includes('Password di Posta cambiata')));
  });
  it('rifiuta le richieste che partono da un altro sito, anche dello stesso dominio', async () => {
    const asks = (url: string, from: string) => api('GET', url, undefined, '', { 'sec-fetch-site': from });
    for (const from of ['cross-site', 'same-site'])
      for (const u of ['/api/me', '/auth/methods']) expect((await asks(u, from)).status, `${u} ${from}`).toBe(403);
    for (const from of ['same-origin', 'none']) expect((await asks('/auth/methods', from)).status, from).toBe(200);
  });
});

describe('dietro https', () => {
  it('usa un cookie __Host- valido solo su connessioni cifrate', async () => {
    ctx = new Engine({
      POSTA_DEVELOPMENT: '0',
      POSTA_REGISTRATION: 'open',
      POSTA_ADDRESS: 'https://posta.example.com',
    });
    await ctx.startUp();
    const r = await api('POST', '/auth/password/register', { username: 'anna', password: PW });
    expect(r.set).toMatch(/^__Host-posta=[\w-]{43}; Path=\/; HttpOnly; SameSite=Lax; Max-Age=\d+; Secure$/);
    const ws = await ctx.injectWS('/api/ws', { headers: { cookie: r.cookie, origin: 'http://localhost' } });
    expect(await new Promise((ok) => ws.on('close', ok))).toBe(4401);
    await ctx.close();
  });
  it('rifiuta di partire con un indirizzo http pubblico o una chiave corta', async () => {
    for (const env of [{ POSTA_ADDRESS: 'http://posta.example.com', POSTA_DEVELOPMENT: '0' }, { POSTA_KEY: 'corta' }]) {
      const m = new Engine(env);
      await expect(m.startUp()).rejects.toThrow(/non parte/);
      await m.close();
    }
  });
});
