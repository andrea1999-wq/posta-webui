import { spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { CalendarEvent, CalendarSource } from '../../../webui/shared/types.js';
import { Motore } from './motore.js';
import { ascolta } from './oauth-finto.js';

/** Calendari contro un server CalDAV vero (Radicale: RADICALE = cartella in cui è installato) e un indirizzo iCal finto. */
const RADICALE = process.env.RADICALE;
const PW = 'segreta-di-anna';
const TZ = 'Europe/Berlin';
let ctx: Motore;
let cookie = '';
let rad: ChildProcess;
let dir = '';
let base = '';
let ics: http.Server;
let icsBase = '';
const chiesti: { url: string; auth?: string | undefined }[] = [];
const FERIE = 'BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:x\r\nBEGIN:VEVENT\r\nUID:f1\r\nDTSTAMP:20260101T000000Z\r\nSUMMARY:Festa <b>finta</b>\r\nDTSTART;VALUE=DATE:20260603\r\nDTEND;VALUE=DATE:20260604\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n';

const api = async (method: string, url: string, body?: unknown, c = cookie) => {
  const r = await ctx.inject({ method, url, headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const eventi = async (from = '2026-06-01T00:00:00Z', to = '2026-07-01T00:00:00Z') => {
  const r = await api('GET', `/api/events?${new URLSearchParams({ from, to, tz: TZ })}`);
  expect(r.status, JSON.stringify(r.json)).toBe(200);
  return r.json as { events: CalendarEvent[]; errors: { error: string }[] };
};
const dav = (metodo: string, url: string, corpo?: string) => fetch(base + url, { method: metodo, headers: { authorization: `Basic ${Buffer.from(`anna:${PW}`).toString('base64')}`, 'content-type': 'application/xml' }, body: corpo });
const file = () => fs.readdirSync(path.join(dir, 'dati/collection-root/anna/lavoro')).filter((f) => f.endsWith('.ics')).map((f) => fs.readFileSync(path.join(dir, 'dati/collection-root/anna/lavoro', f), 'utf8'));
const di = (e: CalendarEvent) => ({ calendarId: e.calendarId, href: e.href, etag: e.etag, recurrenceId: e.recurrenceId, occurrence: e.start });
const ev = (title: string, start: string, end: string, altro = {}) => ({ title, start, end, allDay: start.length === 10, tz: TZ, location: '', description: '', ...altro });

describe.skipIf(!RADICALE)('calendari', () => {
  let lavoro = '';
  beforeAll(async () => {
    dir = fs.mkdtempSync(path.join(os.tmpdir(), 'posta-radicale-'));
    fs.writeFileSync(path.join(dir, 'utenti'), `anna:${PW}\n`);
    // Una porta libera la sceglie il sistema: a caso, ogni tanto era già occupata.
    const prova = http.createServer();
    const porta = await ascolta(prova);
    await new Promise((ok) => prova.close(ok));
    base = `http://127.0.0.1:${porta}`;
    rad = spawn('python3', ['-m', 'radicale', '--server-hosts', `127.0.0.1:${porta}`, '--auth-type', 'htpasswd', '--auth-htpasswd-filename', path.join(dir, 'utenti'), '--auth-htpasswd-encryption', 'plain', '--auth-delay', '0', '--storage-filesystem-folder', path.join(dir, 'dati')], { cwd: dir, env: { ...process.env, PYTHONPATH: RADICALE }, stdio: 'ignore' });
    for (let i = 0; !(await fetch(base).then(() => true, () => false)); i++) {
      if (i > 100) throw new Error('Radicale non parte');
      await new Promise((r) => setTimeout(r, 100));
    }
    const mk = (n: string, nome: string, colore: string, comp: string) => dav('MKCALENDAR', `/anna/${n}/`, `<?xml version="1.0"?><C:mkcalendar xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:A="http://apple.com/ns/ical/"><D:set><D:prop><D:displayname>${nome}</D:displayname><A:calendar-color>${colore}</A:calendar-color><C:supported-calendar-component-set><C:comp name="${comp}"/></C:supported-calendar-component-set></D:prop></D:set></C:mkcalendar>`);
    expect((await mk('lavoro', 'Lavoro &amp; altro', '#FF8800ff', 'VEVENT')).status).toBe(201);
    expect((await mk('spesa', 'Spesa', '#00ff00', 'VTODO')).status).toBe(201);
    ics = http.createServer((req, res) => {
      chiesti.push({ url: req.url!, auth: req.headers.authorization });
      if (req.url === '/altrove') return void res.writeHead(302, { location: 'https://ladro.example.com/' }).end();
      if (req.url === '/pagina') return void res.end('<html>accedi</html>');
      res.writeHead(200, { 'content-type': 'text/calendar' }).end(FERIE);
    });
    await new Promise<void>((ok) => ics.listen(0, '127.0.0.1', ok));
    icsBase = `http://127.0.0.1:${(ics.address() as AddressInfo).port}`;
    ctx = new Motore();
    await ctx.avvia();
    cookie = await ctx.entra('anna');
  });
  afterAll(async () => {
    rad?.kill('SIGKILL');
    ics?.close();
    await ctx?.close();
    if (dir) fs.rmSync(dir, { recursive: true, force: true });
  });

  it('trova da solo i calendari, con nome e colore, e lascia fuori le liste di cose da fare', async () => {
    const no = await api('POST', '/api/calendar-sources', { kind: 'caldav', url: base, user: 'anna', password: 'sbagliata' });
    expect(no.status).toBe(502);
    expect(no.json.error).toContain('non accettati');
    const r = await api('POST', '/api/calendar-sources', { kind: 'caldav', name: 'Casa', url: base, user: 'anna', password: PW });
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    const [f] = r.json as [CalendarSource];
    expect(f).toMatchObject({ kind: 'caldav', name: 'Casa', host: '127.0.0.1', user: 'anna' });
    expect(f.calendars).toEqual([{ id: expect.any(String), name: 'Lavoro & altro', color: '#ff8800', visible: true, writable: true }]);
    expect(JSON.stringify(r.json)).not.toContain(PW);
    lavoro = f.calendars[0]!.id;
    const righe = JSON.stringify(ctx.righe('SELECT hex(password) p, hex(url) u FROM calendar_sources'));
    expect(righe).not.toContain(Buffer.from(PW).toString('hex').toUpperCase());
    expect(righe).not.toContain(Buffer.from('127.0.0.1').toString('hex').toUpperCase());
  });
  it('crea, legge, sposta ed elimina un evento', async () => {
    expect((await api('POST', '/api/events', { calendarId: lavoro, event: ev('Dentista; ore 9', '2026-06-10T07:00:00Z', '2026-06-10T08:00:00Z', { location: 'Via Roma, 1' }) })).status).toBe(200);
    let [e] = (await eventi()).events as [CalendarEvent];
    expect(e).toMatchObject({ title: 'Dentista; ore 9', start: '2026-06-10T07:00:00.000Z', end: '2026-06-10T08:00:00.000Z', location: 'Via Roma, 1', editable: true, recurring: false, allDay: false });
    expect(file()[0]).toContain('DTSTART;TZID=Europe/Berlin:20260610T090000');
    const vecchio = e;
    expect((await api('PUT', '/api/events', { target: di(e), event: ev('Dentista', '2026-06-11T07:00:00Z', '2026-06-11T08:00:00Z') })).status).toBe(200);
    [e] = (await eventi()).events as [CalendarEvent];
    expect(e).toMatchObject({ title: 'Dentista', start: '2026-06-11T07:00:00.000Z', location: '' });
    // Chi aveva davanti la versione di prima non sovrascrive quella nuova.
    expect((await api('PUT', '/api/events', { target: di(vecchio), event: ev('Vecchio', '2026-06-11T07:00:00Z', '2026-06-11T08:00:00Z') })).status).toBe(409);
    expect((await api('POST', '/api/events/delete', { target: di(vecchio), tz: TZ })).status).toBe(409);
    expect((await api('POST', '/api/events/delete', { target: di(e), tz: TZ })).status).toBe(200);
    expect((await eventi()).events).toEqual([]);
  });
  it('gestisce le serie: una ripetizione in meno, tutte spostate', async () => {
    expect((await api('POST', '/api/events', { calendarId: lavoro, event: ev('Palestra', '2026-06-01T16:00:00Z', '2026-06-01T17:00:00Z', { repeat: 'weekly', repeatUntil: '2026-06-22' }) })).status).toBe(200);
    let l = (await eventi()).events;
    expect(l.map((e) => e.start.slice(0, 10))).toEqual(['2026-06-01', '2026-06-08', '2026-06-15', '2026-06-22']);
    expect((await api('PUT', '/api/events', { target: di(l[2]!), event: ev('Palestra', '2026-06-15T17:00:00Z', '2026-06-15T18:00:00Z') })).status).toBe(200);
    l = (await eventi()).events;
    expect(l.map((e) => e.start.slice(11, 13))).toEqual(['17', '17', '17', '17']);
    // Una settimana in più, scelta aprendo una volta qualunque.
    expect(l[1]).toMatchObject({ repeat: 'weekly', repeatUntil: '2026-06-22' });
    expect((await api('PUT', '/api/events', { target: di(l[1]!), event: ev('Palestra', l[1]!.start, l[1]!.end, { repeat: 'weekly', repeatUntil: '2026-06-29', changeRepeat: true }) })).status).toBe(200);
    l = (await eventi()).events;
    expect(l).toHaveLength(5);
    expect((await api('PUT', '/api/events', { target: di(l[1]!), event: ev('Palestra', l[1]!.start, l[1]!.end, { repeat: 'weekly', repeatUntil: '2026-06-22', changeRepeat: true }) })).status).toBe(200);
    l = (await eventi()).events;
    expect((await api('POST', '/api/events/delete', { target: di(l[1]!), single: true, tz: TZ })).status).toBe(200);
    expect((await eventi()).events.map((e) => e.start.slice(0, 10))).toEqual(['2026-06-01', '2026-06-15', '2026-06-22']);
    expect((await api('POST', '/api/events/delete', { target: di((await eventi()).events[0]!), tz: TZ })).status).toBe(200);
    expect(file()).toEqual([]);
  });
  it('un indirizzo iCal si legge soltanto, resta segreto e non si richiede a ogni occhiata', async () => {
    for (const p of ['/pagina', '/altrove']) expect((await api('POST', '/api/calendar-sources', { kind: 'ics', url: icsBase + p })).status, p).toBe(502);
    const r = await api('POST', '/api/calendar-sources', { kind: 'ics', name: 'Feste', url: `${icsBase}/segreto-123.ics` });
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    expect(JSON.stringify(r.json)).not.toContain('segreto-123');
    const feste = (r.json as CalendarSource[]).find((f) => f.kind === 'ics')!;
    expect(feste.calendars[0]!.writable).toBe(false);
    await eventi();
    const prima = chiesti.length;
    const [e] = (await eventi()).events;
    expect(chiesti.length).toBe(prima);
    expect(e).toMatchObject({ title: 'Festa <b>finta</b>', start: '2026-06-03', end: '2026-06-04', allDay: true, editable: false });
    expect(chiesti.every((c) => !c.auth)).toBe(true);
    expect((await api('POST', '/api/events', { calendarId: feste.calendars[0]!.id, event: ev('x', '2026-06-10', '2026-06-11') })).status).toBe(400);
    const c = feste.calendars[0]!;
    expect((await api('PUT', `/api/calendars/${c.id}`, { name: 'Feste', color: '#123456', visible: false })).status).toBe(200);
    expect((await eventi()).events).toEqual([]);
    expect((await api('PUT', `/api/calendars/${c.id}`, { name: 'Feste', color: 'red', visible: true })).status).toBe(400);
    expect((await api('DELETE', `/api/calendar-sources/${feste.id}`)).status).toBe(200);
  });
  it('se il servizio non risponde lo dice e non rompe il resto; i calendari nuovi compaiono rileggendo', async () => {
    await dav('MKCALENDAR', '/anna/nuovo/');
    const [f] = (await api('GET', '/api/calendars')).json as [CalendarSource];
    const r = await api('POST', `/api/calendar-sources/${f.id}/refresh`);
    expect((r.json as CalendarSource[])[0]!.calendars).toHaveLength(2);
    expect((r.json as CalendarSource[])[0]!.calendars.find((c) => c.id === lavoro)).toBeTruthy();
    rad.kill('SIGKILL');
    await new Promise((ok) => rad.once('exit', ok));
    const e = await eventi();
    expect(e.events).toEqual([]);
    expect(e.errors).toHaveLength(2);
  });
  it('ognuno vede solo i suoi', async () => {
    const altro = await ctx.entra('carlo');
    expect((await api('GET', '/api/calendars', undefined, altro)).json).toEqual([]);
    const [f] = (await api('GET', '/api/calendars')).json as [CalendarSource];
    expect((await api('DELETE', `/api/calendar-sources/${f.id}`, undefined, altro)).status).toBe(404);
    expect((await api('PUT', `/api/calendars/${lavoro}`, { name: 'x', color: '#123456', visible: false }, altro)).status).toBe(404);
    expect((await api('POST', '/api/events', { calendarId: lavoro, event: ev('x', '2026-06-10', '2026-06-11') }, altro)).status).toBe(404);
    expect((await api('POST', '/api/events/delete', { target: { calendarId: lavoro, href: '/anna/spesa/x.ics', etag: null, recurrenceId: null }, tz: TZ })).status).toBe(400);
    expect((await api('GET', '/api/calendars', undefined, '')).status).toBe(401);
  });
});
