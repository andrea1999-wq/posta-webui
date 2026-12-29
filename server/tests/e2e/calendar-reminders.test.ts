import http from 'node:http';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { CalendarEvent, CalendarSource } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';
import { ascolta } from './fake-oauth.js';
import { caller, di, ev, PW, RADICALE, startRadicale, TZ } from './radicale.js';

/** Notices before an event, searching among them, and searching for a place. */
let ctx: Motore;
let cookie = '';
let lavoro = '';
let rad: Awaited<ReturnType<typeof startRadicale>>;
let api: ReturnType<typeof caller>['api'];
let eventi: ReturnType<typeof caller>['eventi'];
/** The fake place service, and what it was asked. */
let map: http.Server;
const asked: URL[] = [];

describe.skipIf(!RADICALE)('promemoria, ricerca e luoghi', () => {
  beforeAll(async () => {
    rad = await startRadicale();
    map = http.createServer((req, res) => {
      asked.push(new URL(req.url!, 'http://x'));
      if (req.url!.includes('guasto')) return void res.writeHead(500).end();
      res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ features: [{ properties: { name: 'Colosseo', street: 'Piazza del Colosseo', postcode: '00184', city: 'Roma', country: 'Italia' } }] }));
    });
    ctx = new Motore({ POSTA_LUOGHI: `http://127.0.0.1:${await ascolta(map)}/api/` });
    await ctx.avvia();
    cookie = await ctx.entra('anna');
    ({ api, eventi } = caller(ctx, cookie));
    const [fonte] = (await api('POST', '/api/calendar-sources', { kind: 'caldav', name: 'Casa', url: rad.base, user: 'anna', password: PW })).json as CalendarSource[];
    lavoro = fonte!.calendars.find((c) => c.name.startsWith('Lavoro'))!.id;
  });
  afterAll(async () => {
    rad?.close();
    map?.close();
    await ctx?.close();
  });
  it('cerca fra gli appuntamenti', async () => {
    const fra = (g: number, h = 0) => new Date(Date.now() + g * 86_400_000 + h * 3_600_000).toISOString();
    for (const [t, g, altro] of [['Caffè con Zoè', 20, {}], ['Corso', -30, { repeat: 'weekly' }]] as const) expect((await api('POST', '/api/events', { calendarId: lavoro, event: ev(t, fra(g), fra(g, 1), altro) })).status).toBe(200);
    const cerca = async (q: string) => ((await api('GET', `/api/events/search?${new URLSearchParams({ q, tz: TZ })}`)).json as { events: CalendarEvent[] }).events;
    expect((await cerca('zoe caffe')).map((e) => e.title)).toEqual(['Caffè con Zoè']);
    // Of a series only the next one.
    const corso = await cerca('corso');
    expect(corso.filter((e) => Date.parse(e.start) > Date.now())).toHaveLength(1);
    expect(corso.length).toBeLessThanOrEqual(2);
    expect(await cerca('')).toEqual([]);
    for (const e of [...(await cerca('zoe')), corso[0]!]) expect((await api('POST', '/api/events/delete', { target: di(e), tz: TZ })).status).toBe(200);
    expect(rad.file()).toEqual([]);
  });
  it('avvisa prima di un appuntamento, una volta sola e solo se lo si vuole', async () => {
    const telefono = { endpoint: 'https://push.example.com/calendario', keys: { p256dh: 'BNcRdreALRFXTkOOUHK1EtK2wtaz5Ry4YfYCA_0QTpQtUbVlUls0VJXg7A8u-Ts1XbjhazAkj7I99e8QcYP7DkM', auth: 'tBHItJI5svbpez7KI4CCXg' } };
    expect((await api('POST', '/api/push/subscriptions', telefono)).status).toBe(200);
    const crea = async (t: string, minuti: number) => expect((await api('POST', '/api/events', { calendarId: lavoro, event: ev(t, new Date(Date.now() + minuti * 60_000 + 3000).toISOString(), new Date(Date.now() + (minuti + 30) * 60_000).toISOString(), { reminders: [minuti] }) })).status).toBe(200);
    const arrivati = (t: string) => ctx.spinte.filter((s) => JSON.stringify(s).includes(t));
    // An app that shows them says so; an older one couldn't turn them off, and isn't told.
    const c = new AbortController();
    const linea = async (q = '') => {
      const r = await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications${q}`, { headers: { cookie, 'x-posta': '1' }, signal: c.signal });
      const l = { detto: '' };
      void (async () => { for await (const p of r.body!) l.detto += Buffer.from(p).toString(); })().catch(() => undefined);
      return l;
    };
    const prima = Date.now() - 1000;
    const [vecchia, nuova] = [await linea(), await linea('?appuntamenti=1')];
    await crea('Treno', 15);
    for (let i = 0; i < 60 && !arrivati('Treno').length; i++) await new Promise((r) => setTimeout(r, 250));
    expect(JSON.stringify(arrivati('Treno'))).toContain('fra 15 minuti');
    const { preferences } = (await api('GET', '/api/me')).json;
    expect(preferences.calendarAlerts).toMatchObject({ enabled: true, content: 'full', timed: [30], allDay: [900], forAll: false, muted: [], lateMinutes: 15, refreshMinutes: 10 });
    const alerts = (altro: object) => api('PUT', '/api/preferences', { ...preferences, calendarAlerts: { ...preferences.calendarAlerts, ...altro } });
    expect((await alerts({ refreshMinutes: 1 })).status).toBe(400);
    expect((await alerts({ enabled: false })).status).toBe(200);
    // An app that doesn't know them saves the other preferences: these stay.
    const { calendarAlerts: _, ...old } = preferences;
    expect((await api('PUT', '/api/preferences', old)).json.calendarAlerts.enabled).toBe(false);
    await crea('Aereo', 5);
    await new Promise((r) => setTimeout(r, 6000));
    expect(arrivati('Aereo')).toEqual([]);
    expect(arrivati('Treno')).toHaveLength(1);
    // Whoever reconnects gets what was missed, by the same rule.
    const [vecchia2, nuova2] = [await linea(`?da=${prima}`), await linea(`?da=${prima}&appuntamenti=1`)];
    await new Promise((r) => setTimeout(r, 500));
    c.abort();
    for (const l of [vecchia, nuova, vecchia2, nuova2]) expect(l.detto).toContain('pronto');
    expect([vecchia, nuova, vecchia2, nuova2].map((l) => l.detto.split('"Treno"').length - 1)).toEqual([0, 1, 0, 1]);
    expect(nuova.detto).toContain('"event":true');
    expect(nuova.detto).not.toContain('Aereo');
    expect((await alerts({ enabled: true, muted: [lavoro] })).status).toBe(200);
    await crea('Nave', 10);
    await new Promise((r) => setTimeout(r, 6000));
    expect(arrivati('Nave')).toEqual([]);
    const oggi = [new Date(Date.now() - 86_400_000).toISOString(), new Date(Date.now() + 86_400_000).toISOString()] as const;
    for (const e of (await eventi(...oggi)).events) expect((await api('POST', '/api/events/delete', { target: di(e), tz: TZ })).status).toBe(200);
  });
  it('cerca un luogo una volta sola, e senza risposta lo dice', async () => {
    const cerca = (q: string) => api('GET', `/api/places?${new URLSearchParams({ q })}`);
    expect((await cerca('co')).json).toEqual({ available: true, places: [] });
    expect(asked).toHaveLength(0);
    const r = await cerca('colosseo  roma');
    expect(r.json).toEqual({ available: true, places: [{ title: 'Colosseo', detail: 'Piazza del Colosseo, 00184 Roma, Italia', address: 'Colosseo, Piazza del Colosseo, 00184 Roma, Italia' }] });
    expect((await cerca('Colosseo Roma')).json).toEqual(r.json);
    expect(asked.map((u) => u.searchParams.get('q'))).toEqual(['colosseo roma']);
    expect((await cerca('guasto')).status).toBe(502);
    expect((await cerca('x'.repeat(201))).status).toBe(400);
  });
});
