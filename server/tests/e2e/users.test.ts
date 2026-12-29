import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { Motore } from './engine.js';

/** More users on the same server: links valid once, an owner and managers who see who is there but never their mail, limits for each. */
const PW = 'cavallo batteria graffetta';
let ctx: Motore;
let capo = '';
type R = { status: number; json: Record<string, any>; cookie: string };
async function api(method: string, url: string, body?: unknown, cookie = '', extra: Record<string, string> = {}): Promise<R> {
  const r = await ctx.inject({ method, url, headers: { cookie, 'x-posta': '1', 'content-type': 'application/json', ...extra }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: r.body ? JSON.parse(r.body) : {}, cookie: r.cookies[0]?.split(';')[0] ?? '' };
}
const codice = (r: R) => {
  expect(r.status, JSON.stringify(r.json)).toBe(200);
  const u = new URL(r.json.url);
  // The secret is only after the #, which browsers don't send.
  expect(u.pathname + u.search).toBe('/');
  return /^#invito=([\w-]{43})$/.exec(u.hash)![1]!;
};
const invita = async (note = '') => codice(await api('POST', '/api/users/invites', { note }, capo));
const accetta = (code: string, username: string, password = PW) => api('POST', '/auth/invite/accept', { code, username, password });
const utenti = async () => (await api('GET', '/api/users', undefined, capo)).json as { users: any[]; invites: any[] };
const id = async (nome: string) => (await utenti()).users.find((u) => u.name === nome).id as string;

describe('più utenti sullo stesso server', () => {
  beforeAll(async () => {
    ctx = new Motore({ POSTA_SVILUPPO: '0', POSTA_REGISTRAZIONE: 'primo', POSTA_PROXY: '1' });
    await ctx.avvia();
    const code = /primo utente: (\S+)/.exec(ctx.diario)![1]!;
    capo = (await api('POST', '/auth/password/register', { username: 'capo', password: PW, code })).cookie;
  });
  afterAll(() => ctx.close());

  it('con la registrazione chiusa si entra solo con un invito, una volta sola', async () => {
    expect((await api('POST', '/auth/password/register', { username: 'bea', password: PW })).status).toBe(403);
    const c = await invita('Bea');
    expect((await utenti()).invites).toMatchObject([{ note: 'Bea' }]);
    expect((await api('POST', '/auth/invite', { code: c })).json).toMatchObject({ username: null });
    // Mistakes don't consume the link.
    expect((await accetta(c, 'bea', 'corta')).status).toBe(400);
    expect((await accetta(c, 'CAPO')).status).toBe(409);
    const r = await accetta(c, 'bea');
    expect(r.status).toBe(200);
    expect((await api('GET', '/api/me', undefined, r.cookie)).json).toMatchObject({ name: 'bea', manager: false });
    expect((await accetta(c, 'carlo')).status).toBe(404);
    expect((await api('POST', '/auth/invite', { code: c })).status).toBe(404);
    expect((await utenti()).invites).toEqual([]);
    expect((await api('GET', '/api/security-events', undefined, capo)).json).toEqual(expect.arrayContaining([expect.objectContaining({ kind: 'user-joined', detail: 'bea' }), expect.objectContaining({ kind: 'user-invited', detail: 'Bea' })]));
  });
  it('due persone con lo stesso collegamento nello stesso momento: ne entra una', async () => {
    const c = await invita();
    const r = await Promise.all(['primo', 'secondo', 'terzo'].map((n) => accetta(c, n)));
    expect(r.map((x) => x.status).sort()).toEqual([200, 404, 404]);
  });
  it('un invito tolto non vale più', async () => {
    const c = await invita('Ex');
    const l = (await utenti()).invites;
    expect((await api('DELETE', `/api/users/invites/${l[0].id}`, undefined, capo)).json.invites).toEqual([]);
    expect((await accetta(c, 'ex')).status).toBe(404);
  });
  it('chi non gestisce il server non vede né tocca gli altri', async () => {
    const bea = (await api('POST', '/auth/password/login', { username: 'bea', password: PW })).cookie;
    const i = await id('capo');
    for (const [m, u, b] of [['GET', '/api/users'], ['POST', '/api/users/invites', { note: '' }], ['DELETE', '/api/users/invites/x'], ['POST', `/api/users/${i}/reset`, { password: PW }], ['POST', `/api/users/${i}/delete`, { password: PW }]] as const) {
      expect((await api(m, u, b, bea)).status, `${m} ${u}`).toBe(403);
      expect((await api(m, u, b)).status, `${m} ${u}`).toBe(401);
    }
  });
  it('l\'elenco dice chi c\'è, senza la loro posta', async () => {
    const u = (await utenti()).users;
    expect(u[0]).toMatchObject({ name: 'capo', role: 'owner', me: true, accounts: 0, limits: { accounts: 0, sends: 0, cache: 0 } });
    const bea = u.find((x) => x.name === 'bea');
    expect(Object.keys(bea).sort()).toEqual(['accounts', 'cache', 'createdAt', 'id', 'lastSeen', 'limits', 'me', 'name', 'ownLimits', 'role', 'sends', 'twoFactor']);
    expect(bea).toMatchObject({ role: 'user', me: false, limits: { accounts: 5, sends: 200, cache: 50 }, ownLimits: { accounts: null, sends: null, cache: null } });
  });
  it('chi ha perso l\'accesso rientra: fino ad allora non cambia nulla, poi il vecchio accesso non vale più', async () => {
    const vecchio = (await api('POST', '/auth/password/login', { username: 'bea', password: PW })).cookie;
    const i = await id('bea');
    const chiave = await api('POST', '/api/assistants', { name: 'Claude', scopes: ['mail:read'], accounts: null, days: 30, password: PW }, vecchio);
    expect(chiave.status).toBe(200);
    expect((await api('POST', `/api/users/${i}/reset`, { password: 'sbagliata' }, capo)).status).toBeGreaterThanOrEqual(400);
    const primo = codice(await api('POST', `/api/users/${i}/reset`, { password: PW }, capo));
    const c = codice(await api('POST', `/api/users/${i}/reset`, { password: PW }, capo));
    // Only the last one works, and it isn't among the pending invitations.
    expect((await api('POST', '/auth/invite', { code: primo })).status).toBe(404);
    expect((await utenti()).invites).toEqual([]);
    expect((await api('GET', '/api/me', undefined, vecchio)).status).toBe(200);
    expect((await api('GET', '/api/security-events', undefined, vecchio)).json).toEqual(expect.arrayContaining([expect.objectContaining({ kind: 'access-link' })]));
    expect((await api('POST', '/auth/invite', { code: c })).json).toMatchObject({ username: 'bea' });
    // The name can't be chosen: it's a way back into that user only.
    const r = await accetta(c, 'capo', 'nuova frase lunga');
    expect(r.status).toBe(200);
    expect((await api('GET', '/api/me', undefined, r.cookie)).json).toMatchObject({ name: 'bea' });
    expect((await api('GET', '/api/me', undefined, vecchio)).status).toBe(401);
    expect((await api('POST', '/auth/password/login', { username: 'bea', password: PW })).status).toBe(401);
    expect((await api('GET', '/api/assistants', undefined, r.cookie)).json.tokens).toEqual([]);
    expect((await accetta(c, 'bea')).status).toBe(404);
  });
  it('eliminare un utente chiede la password e toglie tutto; chi gestisce non si toglie', async () => {
    const bea = (await api('POST', '/auth/password/login', { username: 'bea', password: 'nuova frase lunga' })).cookie;
    const i = await id('bea');
    const c = codice(await api('POST', `/api/users/${i}/reset`, { password: PW }, capo));
    expect((await api('POST', `/api/users/${i}/delete`, { password: 'sbagliata' }, capo)).status).toBeGreaterThanOrEqual(400);
    expect((await api('POST', `/api/users/${await id('capo')}/delete`, { password: PW }, capo)).status).toBe(400);
    expect((await api('POST', `/api/users/${await id('capo')}/reset`, { password: PW }, capo)).status).toBe(400);
    expect((await api('GET', '/api/me', undefined, bea)).status).toBe(200);
    const r = await api('POST', `/api/users/${i}/delete`, { password: PW }, capo);
    expect(r.status).toBe(200);
    expect(r.json.users.map((u: any) => u.name)).not.toContain('bea');
    expect((await api('GET', '/api/me', undefined, bea)).status).toBe(401);
    expect((await accetta(c, 'bea')).status).toBe(404);
    expect((await api('POST', `/api/users/${i}/delete`, { password: PW }, capo)).status).toBe(404);
  });
  it('indovinare un collegamento non si può: dopo un po\' chi prova si ferma, gli altri no', async () => {
    const c = await invita();
    const da = (ip: string, code: string) => api('POST', '/auth/invite', { code }, '', { 'x-forwarded-for': ip });
    let ultimo = 0;
    for (let n = 0; n < 40; n++) ultimo = (await da('203.0.113.9', `x${n}`)).status;
    expect(ultimo).toBe(429);
    expect((await da('198.51.100.7', c)).status).toBe(200);
    // Without the app's own header another site can't use it.
    expect((await ctx.inject({ method: 'POST', url: '/auth/invite', headers: { 'content-type': 'application/json' }, payload: JSON.stringify({ code: c }) })).statusCode).toBeGreaterThanOrEqual(400);
  });
  it('più gestori, nominati dal proprietario: agiscono solo su chi non gestisce', async () => {
    const gino = (await accetta(await invita(), 'gino')).cookie;
    const ugo = (await accetta(await invita(), 'ugo')).cookie;
    const [g, u, c] = [await id('gino'), await id('ugo'), await id('capo')];
    expect((await api('POST', `/api/users/${g}/role`, { manager: true, password: 'sbagliata' }, capo)).status).toBeGreaterThanOrEqual(400);
    expect((await api('GET', '/api/users', undefined, gino)).status).toBe(403);
    expect((await api('POST', `/api/users/${g}/role`, { manager: true, password: PW }, capo)).status).toBe(200);
    expect((await api('GET', '/api/me', undefined, gino)).json).toMatchObject({ manager: true, role: 'manager' });
    expect((await api('GET', '/api/security-events', undefined, gino)).json).toEqual(expect.arrayContaining([expect.objectContaining({ kind: 'manager-on', detail: 'capo' })]));
    // The owner's things stay the owner's.
    for (const [m, url, b] of [['POST', `/api/users/${c}/delete`, { password: PW }], ['POST', `/api/users/${c}/reset`, { password: PW }], ['PUT', `/api/users/${c}/limits`, {}], ['POST', `/api/users/${u}/role`, { manager: true, password: PW }], ['POST', `/api/users/${u}/owner`, { password: PW }], ['PUT', '/api/users/limits', {}]] as const)
      expect((await api(m, url, b, gino)).status, `${m} ${url}`).toBe(403);
    // Someone the manager invited joins: they are the one who's told.
    await accetta(codice(await api('POST', '/api/users/invites', { note: '' }, gino)), 'nina');
    expect((await api('GET', '/api/security-events', undefined, gino)).json).toEqual(expect.arrayContaining([expect.objectContaining({ kind: 'user-joined', detail: 'nina' })]));
    expect((await api('POST', `/api/users/${await id('nina')}/delete`, { password: PW }, gino)).status).toBe(200);
    // No longer a manager: their invitations go too.
    const suo = codice(await api('POST', '/api/users/invites', { note: '' }, gino));
    expect((await api('POST', `/api/users/${g}/role`, { manager: false, password: PW }, capo)).status).toBe(200);
    expect((await accetta(suo, 'tardi')).status).toBe(404);
    expect((await api('GET', '/api/users', undefined, gino)).status).toBe(403);
    expect((await api('GET', '/api/me', undefined, ugo)).json).toMatchObject({ manager: false, role: 'user' });
  });
  it('limiti: di tutti o di uno solo', async () => {
    const ugo = (await api('POST', '/auth/password/login', { username: 'ugo', password: PW })).cookie;
    const u = await id('ugo');
    expect((await api('PUT', '/api/users/limits', { accounts: 51 }, capo)).status).toBe(400);
    expect((await api('PUT', '/api/users/limits', { accounts: 3, sends: 10, cache: 20 }, capo)).json.limits).toEqual({ accounts: 3, sends: 10, cache: 20 });
    const suoi = async () => (await utenti()).users.find((x) => x.id === u);
    expect(await suoi()).toMatchObject({ limits: { accounts: 3, sends: 10, cache: 20 } });
    expect((await api('PUT', `/api/users/${u}/limits`, { accounts: 1, sends: null, cache: 0 }, capo)).status).toBe(200);
    expect(await suoi()).toMatchObject({ limits: { accounts: 1, sends: 10, cache: 0 }, ownLimits: { accounts: 1, sends: null, cache: 0 } });
    expect((await api('PUT', `/api/users/${u}/limits`, { accounts: 9 }, ugo)).status).toBe(403);
    expect((await api('PUT', `/api/users/${await id('capo')}/limits`, { accounts: 1 }, capo)).status).toBe(400);
  });
  it('cedere il server: il vecchio proprietario resta gestore e non può riprenderselo', async () => {
    const ugo = (await api('POST', '/auth/password/login', { username: 'ugo', password: PW })).cookie;
    const [u, c] = [await id('ugo'), await id('capo')];
    expect((await api('POST', `/api/users/${u}/owner`, { password: 'sbagliata' }, capo)).status).toBeGreaterThanOrEqual(400);
    expect((await api('POST', `/api/users/${c}/owner`, { password: PW }, capo)).status).toBe(400);
    expect((await api('POST', `/api/users/${u}/owner`, { password: PW }, capo)).status).toBe(200);
    expect((await api('GET', '/api/me', undefined, ugo)).json).toMatchObject({ manager: true, role: 'owner' });
    expect((await api('GET', '/api/me', undefined, capo)).json).toMatchObject({ manager: true, role: 'manager' });
    expect((await api('POST', `/api/users/${u}/owner`, { password: PW }, capo)).status).toBe(403);
    expect((await api('POST', `/api/users/${u}/delete`, { password: PW }, capo)).status).toBe(403);
    // Given back, it's as before.
    expect((await api('POST', `/api/users/${c}/owner`, { password: PW }, ugo)).status).toBe(200);
    expect((await utenti()).users.filter((x) => x.role === 'owner').map((x) => x.name)).toEqual(['capo']);
  });
});
