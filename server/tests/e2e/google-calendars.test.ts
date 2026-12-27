import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { CalendarEvent, CalendarSource } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';
import { ascolta } from './fake-oauth.js';

/** Google calendars against a fake Google: the API listing them and its CalDAV, with the limits it declares. */
const GINA = 'gina@example.com';
const ID = '123-abc.apps.googleusercontent.com';
const CALENDARI = 'https://www.googleapis.com/auth/calendar';
const PERMESSI = `openid ${CALENDARI} https://www.googleapis.com/auth/userinfo.email`;
const LAVORO = 'lavoro#1@group.calendar.google.com';
const FESTE = 'it.italian#holiday@group.v.calendar.google.com';
const TZ = 'Europe/Berlin';
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'posta-google-')), 'google.json');

type Voce = Record<string, unknown> & { id: string };
const voce = (id: string, summary: string, accessRole: string, altro = {}): Voce => ({ id, summary, accessRole, backgroundColor: '#16A765', selected: true, ...altro });
let elenco: Voce[] = [];
/** What Google answers when something goes wrong. */
let guasto: { codice: number; corpo: string; dove?: string } | null = null;
let [buono, revocato, chi, ambito] = ['gettone-1', false, GINA, PERMESSI];
const chieste: { metodo: string; dove: string; q: Record<string, string>; auth: string | undefined; condizione: string | undefined }[] = [];
const eventi = new Map<string, { etag: string; testo: string }>();
let n = 0;
const metti = (cal: string, nome: string, testo: string) => eventi.set(`/caldav/v2/${encodeURIComponent(cal)}/events/${nome}`, { etag: `"${++n}"`, testo });
const vevento = (uid: string, titolo: string, quando: string) => `BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\r\nBEGIN:VEVENT\r\nUID:${uid}\r\nDTSTAMP:20260101T000000Z\r\nSUMMARY:${titolo}\r\n${quando}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n`;

let google: http.Server;
let ctx: Motore;
let cookie = '';
const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const comincia = async (c = cookie) => {
  const { json } = await api('POST', '/api/oauth/google/start', { calendar: true, email: GINA }, c);
  return { id: json.id as string, u: new URL(json.url) };
};
const torna = (q: Record<string, string>, headers: Record<string, string> = {}) => ctx.inject({ method: 'GET', url: `/auth/google/ritorno?${new URLSearchParams(q)}`, headers });
const stato = async (id: string) => (await api('GET', `/api/oauth/google/start/${id}`)).json;
const fonti = async (c = cookie) => (await api('GET', '/api/calendars', undefined, c)).json as CalendarSource[];
const leggi = async (extra = '') => (await api('GET', `/api/events?${new URLSearchParams({ from: '2026-06-01T00:00:00Z', to: '2026-07-01T00:00:00Z', tz: TZ })}${extra}`)).json as { events: CalendarEvent[]; errors: { error: string }[]; stale?: boolean };
const di = (e: CalendarEvent) => ({ calendarId: e.calendarId, href: e.href, etag: e.etag, recurrenceId: e.recurrenceId, occurrence: e.start });
const ev = (title: string, start: string, end: string) => ({ title, start, end, allDay: false, tz: TZ, location: '', description: '' });
const revoche = () => chieste.filter((x) => x.dove === '/revoke');

/** Google's CalDAV: asks for the token, holidays don't go through it, of the conditions it only accepts "if-match". */
function caldav(req: http.IncomingMessage, res: http.ServerResponse, dove: string, corpo: string) {
  const dir = /^(\/caldav\/v2\/[^/]+)\/events\/?$/.exec(dove);
  const cal = decodeURIComponent(dove.split('/')[3] ?? '');
  const xml = (r: string) => res.writeHead(207, { 'content-type': 'application/xml' }).end(`<?xml version="1.0"?><D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">${r}</D:multistatus>`);
  const ok = (href: string, p: string) => `<D:response><D:href>${href}</D:href><D:propstat><D:status>HTTP/1.1 200 OK</D:status><D:prop>${p}</D:prop></D:propstat></D:response>`;
  if (cal === FESTE || !elenco.some((x) => x.id === cal)) return res.writeHead(404).end();
  if (req.headers['if-none-match']) return res.writeHead(400).end();
  // Google writes "%40" even when asked for "@".
  if (dir && req.method === 'PROPFIND') return xml(ok(`/caldav/v2/${encodeURIComponent(cal)}/events/`, '<D:resourcetype><D:collection/><C:calendar/></D:resourcetype>'));
  if (dir && req.method === 'REPORT') return xml([...eventi].filter(([h]) => h.startsWith(`/caldav/v2/${encodeURIComponent(cal)}/`)).map(([h, e]) => ok(h, `<D:getetag>${e.etag}</D:getetag><C:calendar-data>${e.testo}</C:calendar-data>`)).join(''));
  const e = eventi.get(dove);
  if (req.method === 'PUT') {
    if (elenco.find((x) => x.id === cal)!.accessRole === 'reader') return res.writeHead(403).end();
    if (req.headers['if-match'] && req.headers['if-match'] !== e?.etag) return res.writeHead(412).end();
    eventi.set(dove, { etag: `"${++n}"`, testo: corpo });
    return res.writeHead(e ? 204 : 201).end();
  }
  if (!e) return res.writeHead(404).end();
  if (req.method === 'GET') return res.writeHead(200, { etag: e.etag, 'content-type': 'text/calendar' }).end(e.testo);
  if (req.headers['if-match'] !== e.etag) return res.writeHead(412).end();
  eventi.delete(dove);
  res.writeHead(204).end();
}

beforeAll(async () => {
  google = http.createServer((req, res) => {
    let b = '';
    req.on('data', (d) => (b += d)).on('end', () => {
      const u = new URL(req.url!, 'http://x');
      const q = Object.fromEntries(new URLSearchParams(req.method === 'GET' ? u.search : b));
      chieste.push({ metodo: req.method!, dove: u.pathname, q, auth: req.headers.authorization, condizione: req.headers['if-match'] });
      const json = (codice: number, v: unknown) => res.writeHead(codice, { 'content-type': 'application/json' }).end(JSON.stringify(v));
      if (u.pathname === '/revoke') return json(200, {});
      if (u.pathname === '/token') {
        if (q.grant_type === 'refresh_token') return revocato ? json(400, { error: 'invalid_grant' }) : json(200, { access_token: buono, expires_in: 3600 });
        const id = Buffer.from(JSON.stringify({ aud: ID, email: chi, email_verified: true })).toString('base64url');
        return json(200, { access_token: buono, refresh_token: `rinnovo-${chieste.length}`, scope: ambito, id_token: `x.${id}.y` });
      }
      if (req.headers.authorization !== `Bearer ${buono}`) return res.writeHead(401).end();
      if (guasto && u.pathname.startsWith(guasto.dove ?? '/')) return res.writeHead(guasto.codice).end(guasto.corpo);
      if (u.pathname === '/calendar/v3/users/me/calendarList') {
        // Two per page: the list must be read in full.
        const da = Number(q.pageToken ?? 0);
        return json(200, { items: elenco.slice(da, da + 2), ...(da + 2 < elenco.length ? { nextPageToken: String(da + 2) } : {}) });
      }
      if (u.pathname.startsWith('/caldav/v2/')) return caldav(req, res, u.pathname, b);
      res.writeHead(404).end();
    });
  });
  await ascolta(google);
  fs.writeFileSync(file, JSON.stringify({ web: { client_id: ID, client_secret: 'segreto-dell-app' } }));
  ctx = new Motore({ POSTA_GOOGLE_FILE: file, POSTA_PROVA_GOOGLE: `http://127.0.0.1:${(google.address() as AddressInfo).port}/` });
  await ctx.avvia();
  cookie = await ctx.entra('gina');
  elenco = [
    voce(LAVORO, 'Lavoro', 'writer', { summaryOverride: 'Ufficio', backgroundColor: '#FF7537' }),
    voce('collega@example.com', 'Collega', 'freeBusyReader'),
    voce(FESTE, 'Festività', 'reader'),
    voce('squadra@group.calendar.google.com', 'Squadra', 'reader', { selected: undefined }),
    voce(GINA, GINA, 'owner', { primary: true }),
  ];
  metti(GINA, 'e1%40google.com.ics', vevento('e1@google.com', 'Dentista', 'DTSTART;TZID=Europe/Berlin:20260610T100000\r\nDTEND;TZID=Europe/Berlin:20260610T110000'));
  metti(LAVORO, 'e2%40google.com.ics', vevento('e2@google.com', 'Riunione', 'DTSTART:20260602T070000Z\r\nDTEND:20260602T080000Z\r\nRRULE:FREQ=WEEKLY;COUNT=3'));
});
afterAll(async () => {
  await ctx.close();
  google.close();
  fs.rmSync(path.dirname(file), { recursive: true });
});

describe('calendari di Google', () => {
  let mio = '';
  it('chiede solo il permesso dei calendari e li collega con nomi, colori e diritti loro', async () => {
    const { id, u } = await comincia();
    expect(u.searchParams.get('scope')).toBe(`openid email ${CALENDARI}`);
    const r = await torna({ state: id, code: 'codice' });
    expect(r.statusCode, r.body).toBe(200);
    expect(r.body).toContain('I calendari di gina@example.com sono in Posta');
    expect(await stato(id)).toMatchObject({ state: 'done', warning: null });
    const [f, ...altre] = await fonti();
    expect(altre).toEqual([]);
    expect(f).toMatchObject({ kind: 'google', name: 'Google', user: GINA });
    // The main one first; holidays don't go through CalDAV and there's nothing to see of those only showing busy times.
    expect(f!.calendars.map((c) => [c.name, c.color, c.writable, c.visible])).toEqual([[GINA, '#16a765', true, true], ['Ufficio', '#ff7537', true, true], ['Squadra', '#16a765', false, false]]);
    mio = f!.calendars[0]!.id;
    expect(JSON.stringify(f)).not.toMatch(/rinnovo|gettone|segreto/);
    expect((await api('GET', '/api/accounts')).json).toEqual([]);
    expect((await torna({ state: id, code: 'codice' })).statusCode).toBe(400);
  });
  it('mostra gli eventi, ne crea, ne cambia e ne toglie', async () => {
    let l = await leggi();
    expect(l.errors).toEqual([]);
    expect(l.events.map((e) => e.title)).toEqual(['Riunione', 'Riunione', 'Dentista', 'Riunione']);
    expect((await api('POST', '/api/events', { calendarId: mio, event: ev('Cena', '2026-06-20T18:00:00Z', '2026-06-20T20:00:00Z') })).status).toBe(200);
    const nuovo = (await leggi()).events.find((e) => e.title === 'Cena')!;
    expect(new Date(nuovo.start).toISOString()).toBe('2026-06-20T18:00:00.000Z');
    expect(nuovo).toMatchObject({ calendarId: mio, editable: true, title: 'Cena' });
    const r = await api('PUT', '/api/events', { target: di(nuovo), event: ev('Cena da Anna', '2026-06-20T17:00:00Z', '2026-06-20T20:00:00Z') });
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    expect(chieste.at(-1)).toMatchObject({ metodo: 'PUT', condizione: nuovo.etag });
    // The first etag is no longer valid: someone changed the event meanwhile.
    expect((await api('POST', '/api/events/delete', { target: di(nuovo), tz: TZ })).status).toBe(409);
    l = await leggi();
    expect((await api('POST', '/api/events/delete', { target: di(l.events.find((e) => e.title === 'Cena da Anna')!), tz: TZ })).status).toBe(200);
    expect((await leggi()).events.map((e) => e.title)).not.toContain('Cena da Anna');
    const dentista = l.events.find((e) => e.title === 'Dentista')!;
    expect((await api('POST', '/api/events/delete', { target: { ...di(dentista), href: dentista.href.replace('gina', 'anna') }, tz: TZ })).status).toBe(400);
  });
  it('il gettone di rinnovo sul disco è cifrato, e dopo un riavvio i calendari ci sono ancora', async () => {
    const [r] = ctx.righe("SELECT kind, username, hex(password) p FROM calendar_sources");
    expect(r).toMatchObject({ kind: 'google', username: GINA });
    expect(Buffer.from(String(r!.p), 'hex').toString('latin1')).not.toContain('rinnovo');
    await ctx.ferma('SIGTERM');
    await ctx.avvia();
    expect((await leggi()).events.map((e) => e.title)).toContain('Dentista');
  });
  it('rilegge l’elenco tenendo nomi e colori scelti qui', async () => {
    const [f] = await fonti();
    await api('PUT', `/api/calendars/${mio}`, { name: 'Mio', color: '#112233', visible: true });
    elenco = [...elenco.filter((x) => x.id !== LAVORO), voce('nuovo@group.calendar.google.com', 'Nuovo', 'owner')];
    const l = (await api('POST', `/api/calendar-sources/${f!.id}/refresh`)).json as CalendarSource[];
    expect(l[0]!.calendars.map((c) => c.name)).toEqual(['Mio', 'Squadra', 'Nuovo']);
  });
  it('un guasto di Google non cancella calendari, e dice che cosa fare', async () => {
    const [f] = await fonti();
    const prova = async (codice: number, corpo: string, testo: string, negliEventi = testo, dove?: string) => {
      guasto = { codice, corpo, dove };
      const r = await api('POST', `/api/calendar-sources/${f!.id}/refresh`);
      expect(r.status).toBeGreaterThanOrEqual(400);
      expect(r.json.error).toContain(testo);
      // Events come from the other API.
      expect((await leggi()).errors[0]!.error).toContain(negliEventi);
      guasto = null;
    };
    await prova(403, '{"error":{"errors":[{"reason":"accessNotConfigured"}],"message":"Google Calendar API has not been used in project 1"}}', 'Su Google è spenta Google Calendar API.', 'Su Google è spenta CalDAV API.');
    await prova(403, 'CalDAV API has not been used in project 1', 'Su Google è spenta CalDAV API.', undefined, '/caldav/');
    await prova(403, '{"error":{"errors":[{"reason":"rateLimitExceeded"}]}}', 'non risponde');
    await prova(503, '', 'non risponde');
    expect((await fonti())[0]!.calendars).toHaveLength(3);
  });
  it('al clic arrivano subito gli eventi già letti, da aggiornare, anche con Google fermo', async () => {
    const vivi = await leggi();
    expect(vivi.stale).toBeUndefined();
    guasto = { codice: 503, corpo: '' };
    const pronti = await leggi('&fast=1');
    expect(pronti).toEqual({ ...vivi, stale: true });
    expect((await leggi()).errors).not.toEqual([]);
    guasto = null;
  });
  it('se il permesso viene tolto lo dice, e ricollegando tornano gli stessi calendari', async () => {
    [buono, revocato] = ['gettone-2', true];
    // The first refusal makes it forget the old token, then Google says the permission is gone.
    for (let i = 0; i < 2; i++) expect((await leggi()).errors[0]!.error).toContain('ricollegali da Calendari');
    revocato = false;
    const { id } = await comincia();
    expect((await torna({ state: id, code: 'c' })).statusCode).toBe(200);
    const l = await fonti();
    expect(l).toHaveLength(1);
    expect(l[0]!.calendars[0]).toMatchObject({ id: mio, name: 'Mio', color: '#112233' });
    expect((await leggi()).errors).toEqual([]);
  });
  it('senza il permesso dei calendari non si collega niente; con Microsoft non si comincia', async () => {
    ambito = 'openid https://mail.google.com/ https://www.googleapis.com/auth/calendar.readonly';
    const { id } = await comincia();
    expect((await torna({ state: id, code: 'c' })).statusCode).toBe(400);
    expect((await stato(id)).error).toContain('vedere e cambiare i calendari');
    ambito = PERMESSI;
    expect((await api('POST', '/api/oauth/microsoft/start', { calendar: true })).status).toBe(400);
    // The "google" type only connects through Google.
    expect((await api('POST', '/api/calendar-sources', { kind: 'google', name: 'x', url: 'https://example.com', user: GINA, password: 'x' })).status).toBe(400);
  });
  it('con più utenti si chiede di chi è questa Posta, e un altro non può usare il collegamento', async () => {
    const carlo = await ctx.entra('carlo');
    let g = await comincia();
    const r = await torna({ state: g.id, code: 'c' });
    expect(r.body).toContain('i tuoi calendari Google alla Posta di <b>gina</b>');
    expect(await stato(g.id)).toEqual({ state: 'wait' });
    g = await comincia();
    expect((await torna({ state: g.id, code: 'c' }, { cookie: carlo })).statusCode).toBe(400);
    expect(await fonti(carlo)).toEqual([]);
    expect((await api('DELETE', `/api/calendar-sources/${(await fonti())[0]!.id}`, undefined, carlo)).status).toBe(404);
  });
  it('scollegandoli il permesso si chiude da Google, ma solo se non serve più a nessuno', async () => {
    const carlo = await ctx.entra('carlo');
    const g = await comincia(carlo);
    expect((await torna({ state: g.id, code: 'c' }, { cookie: carlo })).statusCode).toBe(200);
    expect((await api('DELETE', `/api/calendar-sources/${(await fonti(carlo))[0]!.id}`, undefined, carlo)).json).toEqual([]);
    expect(revoche()).toEqual([]);
    expect((await leggi()).errors).toEqual([]);
    expect((await api('DELETE', `/api/calendar-sources/${(await fonti())[0]!.id}`)).json).toEqual([]);
    expect(revoche()).toHaveLength(1);
    expect(revoche()[0]!.q.token).toMatch(/^rinnovo-/);
    expect(ctx.righe('SELECT count(*) q FROM calendars')[0]!.q).toBe(0);
  });
  it('nel registro del server non finiscono gettoni o codici', () => {
    expect(ctx.diario).not.toMatch(/rinnovo-\d|gettone-\d|segreto-dell-app|codice/);
  });
});
