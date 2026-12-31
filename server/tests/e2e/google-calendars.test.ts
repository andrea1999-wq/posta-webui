import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { CalendarEvent, CalendarSource } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';
import { listen } from './fake-oauth.js';

/** Google calendars against a fake Google: the API listing them and its CalDAV, with the limits it declares. */
const GINA = 'gina@example.com';
const ID = '123-abc.apps.googleusercontent.com';
const CALENDARS = 'https://www.googleapis.com/auth/calendar';
const PERMISSIONS = `openid ${CALENDARS} https://www.googleapis.com/auth/userinfo.email`;
const JOB = 'lavoro#1@group.calendar.google.com';
const PUBLIC_HOLIDAYS = 'it.italian#holiday@group.v.calendar.google.com';
const TZ = 'Europe/Berlin';
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'posta-google-')), 'google.json');

type EventEntry = Record<string, unknown> & { id: string };
const item = (id: string, summary: string, accessRole: string, other = {}): EventEntry => ({
  id,
  summary,
  accessRole,
  backgroundColor: '#16A765',
  selected: true,
  ...other,
});
let listing: EventEntry[] = [];
/** What Google answers when something goes wrong. */
let broken: { code: number; body: string; where?: string } | null = null;
/** What it answers to the changes: to some of them, or for a while. */
let refusal: { body: string; times: number; name?: string } | null = null;
let [good, revoked, who, scope] = ['gettone-1', false, GINA, PERMISSIONS];
const requests: {
  method: string;
  where: string;
  q: Record<string, string>;
  auth: string | undefined;
  condition: string | undefined;
}[] = [];
const events = new Map<string, { etag: string; text: string }>();
let n = 0;
const put = (cal: string, name: string, text: string) =>
  events.set(`/caldav/v2/${encodeURIComponent(cal)}/events/${name}`, { etag: `"${++n}"`, text });
const vevento = (uid: string, title: string, when: string) =>
  `BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\r\nBEGIN:VEVENT\r\nUID:${uid}\r\nDTSTAMP:20260101T000000Z\r\nSUMMARY:${title}\r\n${when}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n`;

let google: http.Server;
let ctx: Engine;
let cookie = '';
const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({
    method,
    url,
    headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const begin = async (c = cookie) => {
  const { json } = await api('POST', '/api/oauth/google/start', { calendar: true, email: GINA }, c);
  return { id: json.id as string, u: new URL(json.url) };
};
const callback = (q: Record<string, string>, headers: Record<string, string> = {}) =>
  ctx.inject({ method: 'GET', url: `/auth/google/ritorno?${new URLSearchParams(q)}`, headers });
const state = async (id: string) => (await api('GET', `/api/oauth/google/start/${id}`)).json;
const sources = async (c = cookie) => (await api('GET', '/api/calendars', undefined, c)).json as CalendarSource[];
const read = async (extra = '') =>
  (
    await api(
      'GET',
      `/api/events?${new URLSearchParams({ from: '2026-06-01T00:00:00Z', to: '2026-07-01T00:00:00Z', tz: TZ })}${extra}`,
    )
  ).json as { events: CalendarEvent[]; errors: { error: string }[]; stale?: boolean };
const targetOf = (e: CalendarEvent) => ({
  calendarId: e.calendarId,
  href: e.href,
  etag: e.etag,
  recurrenceId: e.recurrenceId,
  occurrence: e.start,
});
const ev = (title: string, start: string, end: string) => ({
  title,
  start,
  end,
  allDay: false,
  tz: TZ,
  location: '',
  description: '',
});
const revocations = () => requests.filter((x) => x.where === '/revoke');

/** Google's CalDAV: asks for the token, holidays don't go through it, of the conditions it only accepts "if-match". */
function caldav(req: http.IncomingMessage, res: http.ServerResponse, where: string, body: string) {
  const dir = /^(\/caldav\/v2\/[^/]+)\/events\/?$/.exec(where);
  const cal = decodeURIComponent(where.split('/')[3] ?? '');
  const xml = (r: string) =>
    res
      .writeHead(207, { 'content-type': 'application/xml' })
      .end(
        `<?xml version="1.0"?><D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">${r}</D:multistatus>`,
      );
  const ok = (href: string, p: string) =>
    `<D:response><D:href>${href}</D:href><D:propstat><D:status>HTTP/1.1 200 OK</D:status><D:prop>${p}</D:prop></D:propstat></D:response>`;
  if (cal === PUBLIC_HOLIDAYS || !listing.some((x) => x.id === cal)) return res.writeHead(404).end();
  if (req.headers['if-none-match']) return res.writeHead(400).end();
  // Google writes "%40" even when asked for "@".
  if (dir && req.method === 'PROPFIND')
    return xml(
      ok(
        `/caldav/v2/${encodeURIComponent(cal)}/events/`,
        '<D:resourcetype><D:collection/><C:calendar/></D:resourcetype>',
      ),
    );
  if (dir && req.method === 'REPORT')
    return xml(
      [...events]
        .filter(([h]) => h.startsWith(`/caldav/v2/${encodeURIComponent(cal)}/`))
        .map(([h, e]) => ok(h, `<D:getetag>${e.etag}</D:getetag><C:calendar-data>${e.text}</C:calendar-data>`))
        .join(''),
    );
  const e = events.get(where);
  if (req.method === 'PUT') {
    if (listing.find((x) => x.id === cal)!.accessRole === 'reader') return res.writeHead(403).end();
    if (refusal && refusal.times > 0 && where.includes(refusal.name ?? '')) {
      refusal.times--;
      return res.writeHead(403).end(refusal.body);
    }
    if (req.headers['if-match'] && req.headers['if-match'] !== e?.etag) return res.writeHead(412).end();
    events.set(where, { etag: `"${++n}"`, text: body });
    return res.writeHead(e ? 204 : 201).end();
  }
  if (!e) return res.writeHead(404).end();
  if (req.method === 'GET') return res.writeHead(200, { etag: e.etag, 'content-type': 'text/calendar' }).end(e.text);
  if (req.headers['if-match'] !== e.etag) return res.writeHead(412).end();
  events.delete(where);
  res.writeHead(204).end();
}

beforeAll(async () => {
  google = http.createServer((req, res) => {
    let b = '';
    req
      .on('data', (d) => (b += d))
      .on('end', () => {
        const u = new URL(req.url!, 'http://x');
        const q = Object.fromEntries(new URLSearchParams(req.method === 'GET' ? u.search : b));
        requests.push({
          method: req.method!,
          where: u.pathname,
          q,
          auth: req.headers.authorization,
          condition: req.headers['if-match'],
        });
        const json = (code: number, v: unknown) =>
          res.writeHead(code, { 'content-type': 'application/json' }).end(JSON.stringify(v));
        if (u.pathname === '/revoke') return json(200, {});
        if (u.pathname === '/token') {
          if (q.grant_type === 'refresh_token')
            return revoked
              ? json(400, { error: 'invalid_grant' })
              : json(200, { access_token: good, expires_in: 3600 });
          const id = Buffer.from(JSON.stringify({ aud: ID, email: who, email_verified: true })).toString('base64url');
          return json(200, {
            access_token: good,
            refresh_token: `rinnovo-${requests.length}`,
            scope: scope,
            id_token: `x.${id}.y`,
          });
        }
        if (req.headers.authorization !== `Bearer ${good}`) return res.writeHead(401).end();
        if (broken && u.pathname.startsWith(broken.where ?? '/')) return res.writeHead(broken.code).end(broken.body);
        if (u.pathname === '/calendar/v3/users/me/calendarList') {
          // Two per page: the list must be read in full.
          const from = Number(q.pageToken ?? 0);
          return json(200, {
            items: listing.slice(from, from + 2),
            ...(from + 2 < listing.length ? { nextPageToken: String(from + 2) } : {}),
          });
        }
        if (u.pathname.startsWith('/caldav/v2/')) return caldav(req, res, u.pathname, b);
        res.writeHead(404).end();
      });
  });
  await listen(google);
  fs.writeFileSync(file, JSON.stringify({ web: { client_id: ID, client_secret: 'segreto-dell-app' } }));
  ctx = new Engine({
    POSTA_GOOGLE_FILE: file,
    POSTA_TEST_GOOGLE: `http://127.0.0.1:${(google.address() as AddressInfo).port}/`,
  });
  await ctx.startUp();
  cookie = await ctx.enter('gina');
  listing = [
    item(JOB, 'Lavoro', 'writer', { summaryOverride: 'Ufficio', backgroundColor: '#FF7537' }),
    item('collega@example.com', 'Collega', 'freeBusyReader'),
    item(PUBLIC_HOLIDAYS, 'Festività', 'reader'),
    item('squadra@group.calendar.google.com', 'Squadra', 'reader', { selected: undefined }),
    item(GINA, GINA, 'owner', { primary: true }),
  ];
  put(
    GINA,
    'e1%40google.com.ics',
    vevento(
      'e1@google.com',
      'Dentista',
      'DTSTART;TZID=Europe/Berlin:20260610T100000\r\nDTEND;TZID=Europe/Berlin:20260610T110000',
    ),
  );
  put(
    JOB,
    'e2%40google.com.ics',
    vevento(
      'e2@google.com',
      'Riunione',
      'DTSTART:20260602T070000Z\r\nDTEND:20260602T080000Z\r\nRRULE:FREQ=WEEKLY;COUNT=3',
    ),
  );
});
afterAll(async () => {
  await ctx.close();
  google.close();
  fs.rmSync(path.dirname(file), { recursive: true });
});

describe('calendari di Google', () => {
  let own = '';
  it('chiede solo il permesso dei calendari e li collega con nomi, colori e diritti loro', async () => {
    const { id, u } = await begin();
    expect(u.searchParams.get('scope')).toBe(`openid email ${CALENDARS}`);
    const r = await callback({ state: id, code: 'codice' });
    expect(r.statusCode, r.body).toBe(200);
    expect(r.body).toContain('I calendari di gina@example.com sono in Posta');
    expect(await state(id)).toMatchObject({ state: 'done', warning: null });
    const [f, ...others] = await sources();
    expect(others).toEqual([]);
    expect(f).toMatchObject({ kind: 'google', name: 'Google', user: GINA });
    // The main one first; holidays don't go through CalDAV and there's nothing to see of those only showing busy times.
    expect(f!.calendars.map((c) => [c.name, c.color, c.writable, c.visible])).toEqual([
      [GINA, '#16a765', true, true],
      ['Ufficio', '#ff7537', true, true],
      ['Squadra', '#16a765', false, false],
    ]);
    own = f!.calendars[0]!.id;
    expect(JSON.stringify(f)).not.toMatch(/rinnovo|gettone|segreto/);
    expect((await api('GET', '/api/accounts')).json).toEqual([]);
    expect((await callback({ state: id, code: 'codice' })).statusCode).toBe(400);
  });
  it('mostra gli eventi, ne crea, ne cambia e ne toglie', async () => {
    let l = await read();
    expect(l.errors).toEqual([]);
    expect(l.events.map((e) => e.title)).toEqual(['Riunione', 'Riunione', 'Dentista', 'Riunione']);
    expect(
      (
        await api('POST', '/api/events', {
          calendarId: own,
          event: ev('Cena', '2026-06-20T18:00:00Z', '2026-06-20T20:00:00Z'),
        })
      ).status,
    ).toBe(200);
    const created = (await read()).events.find((e) => e.title === 'Cena')!;
    expect(new Date(created.start).toISOString()).toBe('2026-06-20T18:00:00.000Z');
    expect(created).toMatchObject({ calendarId: own, editable: true, title: 'Cena' });
    const r = await api('PUT', '/api/events', {
      target: targetOf(created),
      event: ev('Cena da Anna', '2026-06-20T17:00:00Z', '2026-06-20T20:00:00Z'),
    });
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    expect(requests.at(-1)).toMatchObject({ method: 'PUT', condition: created.etag });
    // The first etag is no longer valid: someone changed the event meanwhile.
    expect((await api('POST', '/api/events/delete', { target: targetOf(created), tz: TZ })).status).toBe(409);
    l = await read();
    expect(
      (
        await api('POST', '/api/events/delete', {
          target: targetOf(l.events.find((e) => e.title === 'Cena da Anna')!),
          tz: TZ,
        })
      ).status,
    ).toBe(200);
    expect((await read()).events.map((e) => e.title)).not.toContain('Cena da Anna');
    const dentist = l.events.find((e) => e.title === 'Dentista')!;
    expect(
      (
        await api('POST', '/api/events/delete', {
          target: { ...targetOf(dentist), href: dentist.href.replace('gina', 'anna') },
          tz: TZ,
        })
      ).status,
    ).toBe(400);
  });
  it('un file con molti eventi: aspetta se Google lo chiede, e uno rifiutato non ferma gli altri', async () => {
    const days = [1, 2, 3, 4];
    const content = `BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:x\r\n${days
      .map(
        (d) =>
          `BEGIN:VEVENT\r\nUID:molti-${d}@example.com\r\nDTSTAMP:20260101T000000Z\r\nSUMMARY:Molti ${d}\r\nDTSTART;VALUE=DATE:2026060${d}\r\nDTEND;VALUE=DATE:2026060${d + 1}\r\nEND:VEVENT\r\n`,
      )
      .join('')}END:VCALENDAR\r\n`;
    const keep = () => api('POST', '/api/invite/file/keep', { content, tz: TZ, calendarId: own });
    const inside = () => [...events.keys()].filter((h) => h.includes('molti-')).length;
    const changes = () => requests.filter((x) => x.method === 'PUT').length;
    refusal = { body: '<error><code>forbidden</code><m>di gina@example.com</m></error>', times: 99, name: 'molti-2' };
    const r = await keep();
    expect(r.status).toBe(502);
    expect(r.json.error).toContain('3 eventi su 4 sono a posto');
    expect(r.json.error).toContain('forbidden');
    expect(inside()).toBe(3);
    // Why is in the log, without addresses.
    expect(ctx.journal).toMatch(/modifica rifiutata dal calendario.*forbidden di …/);
    // Again: only the missing one is written, after the pause Google wants.
    refusal = { body: 'Calendar usage limits exceeded.', times: 1 };
    const before = changes();
    expect((await keep()).json).toEqual({ added: 1, updated: 3, removed: 0 });
    expect(changes() - before).toBe(2);
    expect(inside()).toBe(4);
    refusal = null;
    for (const h of [...events.keys()]) if (h.includes('molti-')) events.delete(h);
  }, 40_000);
  it('il gettone di rinnovo sul disco è cifrato, e dopo un riavvio i calendari ci sono ancora', async () => {
    const [r] = ctx.rows('SELECT kind, username, hex(password) p FROM calendar_sources');
    expect(r).toMatchObject({ kind: 'google', username: GINA });
    expect(Buffer.from(String(r!.p), 'hex').toString('latin1')).not.toContain('rinnovo');
    await ctx.stop('SIGTERM');
    await ctx.startUp();
    expect((await read()).events.map((e) => e.title)).toContain('Dentista');
  });
  it('rilegge l’elenco tenendo nomi e colori scelti qui', async () => {
    const [f] = await sources();
    await api('PUT', `/api/calendars/${own}`, { name: 'Mio', color: '#112233', visible: true });
    listing = [...listing.filter((x) => x.id !== JOB), item('nuovo@group.calendar.google.com', 'Nuovo', 'owner')];
    const l = (await api('POST', `/api/calendar-sources/${f!.id}/refresh`)).json as CalendarSource[];
    expect(l[0]!.calendars.map((c) => c.name)).toEqual(['Mio', 'Squadra', 'Nuovo']);
  });
  it('un guasto di Google non cancella calendari, e dice che cosa fare', async () => {
    const [f] = await sources();
    const attempt = async (code: number, body: string, text: string, inEvents = text, where?: string) => {
      broken = { code, body, where };
      const r = await api('POST', `/api/calendar-sources/${f!.id}/refresh`);
      expect(r.status).toBeGreaterThanOrEqual(400);
      expect(r.json.error).toContain(text);
      // Events come from the other API.
      expect((await read()).errors[0]!.error).toContain(inEvents);
      broken = null;
    };
    await attempt(
      403,
      '{"error":{"errors":[{"reason":"accessNotConfigured"}],"message":"Google Calendar API has not been used in project 1"}}',
      'Su Google è spenta Google Calendar API.',
      'Su Google è spenta CalDAV API.',
    );
    await attempt(
      403,
      'CalDAV API has not been used in project 1',
      'Su Google è spenta CalDAV API.',
      undefined,
      '/caldav/',
    );
    await attempt(403, '{"error":{"errors":[{"reason":"rateLimitExceeded"}]}}', 'non risponde');
    await attempt(503, '', 'non risponde');
    expect((await sources())[0]!.calendars).toHaveLength(3);
  });
  it('al clic arrivano subito gli eventi già letti, da aggiornare, anche con Google fermo', async () => {
    const alive = await read();
    expect(alive.stale).toBeUndefined();
    broken = { code: 503, body: '' };
    const prepared = await read('&fast=1');
    expect(prepared).toEqual({ ...alive, stale: true });
    expect((await read()).errors).not.toEqual([]);
    broken = null;
  });
  it('se il permesso viene tolto lo dice, e ricollegando tornano gli stessi calendari', async () => {
    [good, revoked] = ['gettone-2', true];
    // The first refusal makes it forget the old token, then Google says the permission is gone.
    for (let i = 0; i < 2; i++) expect((await read()).errors[0]!.error).toContain('ricollegali da Calendari');
    revoked = false;
    const { id } = await begin();
    expect((await callback({ state: id, code: 'c' })).statusCode).toBe(200);
    const l = await sources();
    expect(l).toHaveLength(1);
    expect(l[0]!.calendars[0]).toMatchObject({ id: own, name: 'Mio', color: '#112233' });
    expect((await read()).errors).toEqual([]);
  });
  it('senza il permesso dei calendari non si collega niente; con Microsoft non si comincia', async () => {
    scope = 'openid https://mail.google.com/ https://www.googleapis.com/auth/calendar.readonly';
    const { id } = await begin();
    expect((await callback({ state: id, code: 'c' })).statusCode).toBe(400);
    expect((await state(id)).error).toContain('vedere e cambiare i calendari');
    scope = PERMISSIONS;
    expect((await api('POST', '/api/oauth/microsoft/start', { calendar: true })).status).toBe(400);
    // The "google" type only connects through Google.
    expect(
      (
        await api('POST', '/api/calendar-sources', {
          kind: 'google',
          name: 'x',
          url: 'https://example.com',
          user: GINA,
          password: 'x',
        })
      ).status,
    ).toBe(400);
  });
  it('con più utenti si chiede di chi è questa Posta, e un altro non può usare il collegamento', async () => {
    const carlo = await ctx.enter('carlo');
    let g = await begin();
    const r = await callback({ state: g.id, code: 'c' });
    expect(r.body).toContain('i tuoi calendari Google alla Posta di <b>gina</b>');
    expect(await state(g.id)).toEqual({ state: 'wait' });
    g = await begin();
    expect((await callback({ state: g.id, code: 'c' }, { cookie: carlo })).statusCode).toBe(400);
    expect(await sources(carlo)).toEqual([]);
    expect((await api('DELETE', `/api/calendar-sources/${(await sources())[0]!.id}`, undefined, carlo)).status).toBe(
      404,
    );
  });
  it('scollegandoli il permesso si chiude da Google, ma solo se non serve più a nessuno', async () => {
    const carlo = await ctx.enter('carlo');
    const g = await begin(carlo);
    expect((await callback({ state: g.id, code: 'c' }, { cookie: carlo })).statusCode).toBe(200);
    expect(
      (await api('DELETE', `/api/calendar-sources/${(await sources(carlo))[0]!.id}`, undefined, carlo)).json,
    ).toEqual([]);
    expect(revocations()).toEqual([]);
    expect((await read()).errors).toEqual([]);
    expect((await api('DELETE', `/api/calendar-sources/${(await sources())[0]!.id}`)).json).toEqual([]);
    expect(revocations()).toHaveLength(1);
    expect(revocations()[0]!.q.token).toMatch(/^rinnovo-/);
    expect(ctx.rows('SELECT count(*) q FROM calendars')[0]!.q).toBe(0);
  });
  it('nel registro del server non finiscono gettoni o codici', () => {
    expect(ctx.journal).not.toMatch(/rinnovo-\d|gettone-\d|segreto-dell-app|codice/);
  });
});
