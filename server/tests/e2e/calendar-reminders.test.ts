import http from 'node:http';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { CalendarEvent, CalendarSource } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';
import { listen } from './fake-oauth.js';
import { caller, targetOf, ev, PW, RADICALE, startRadicale, TZ } from './radicale.js';

/** Notices before an event, searching among them, and searching for a place. */
let ctx: Engine;
let cookie = '';
let job = '';
let rad: Awaited<ReturnType<typeof startRadicale>>;
let api: ReturnType<typeof caller>['api'];
let events: ReturnType<typeof caller>['events'];
/** The fake place service, and what it was asked. */
let map: http.Server;
const asked: URL[] = [];

describe.skipIf(!RADICALE)('promemoria, ricerca e luoghi', () => {
  beforeAll(async () => {
    rad = await startRadicale();
    map = http.createServer((req, res) => {
      asked.push(new URL(req.url!, 'http://x'));
      if (req.url!.includes('guasto')) return void res.writeHead(500).end();
      res.writeHead(200, { 'content-type': 'application/json' }).end(
        JSON.stringify({
          features: [
            {
              properties: {
                name: 'Colosseo',
                street: 'Piazza del Colosseo',
                postcode: '00184',
                city: 'Roma',
                country: 'Italia',
              },
            },
          ],
        }),
      );
    });
    ctx = new Engine({ POSTA_PLACES: `http://127.0.0.1:${await listen(map)}/api/` });
    await ctx.startUp();
    cookie = await ctx.enter('anna');
    ({ api, events } = caller(ctx, cookie));
    const [source] = (
      await api('POST', '/api/calendar-sources', {
        kind: 'caldav',
        name: 'Casa',
        url: rad.base,
        user: 'anna',
        password: PW,
      })
    ).json as CalendarSource[];
    job = source!.calendars.find((c) => c.name.startsWith('Lavoro'))!.id;
  });
  afterAll(async () => {
    rad?.close();
    map?.close();
    await ctx?.close();
  });
  it('cerca fra gli appuntamenti', async () => {
    const between = (g: number, h = 0) => new Date(Date.now() + g * 86_400_000 + h * 3_600_000).toISOString();
    for (const [t, g, other] of [
      ['Caffè con Zoè', 20, {}],
      ['Corso', -30, { repeat: 'weekly' }],
    ] as const)
      expect(
        (await api('POST', '/api/events', { calendarId: job, event: ev(t, between(g), between(g, 1), other) })).status,
      ).toBe(200);
    const search = async (q: string) =>
      (
        (await api('GET', `/api/events/search?${new URLSearchParams({ q, tz: TZ })}`)).json as {
          events: CalendarEvent[];
        }
      ).events;
    expect((await search('zoe caffe')).map((e) => e.title)).toEqual(['Caffè con Zoè']);
    // Of a series only the next one.
    const course = await search('corso');
    expect(course.filter((e) => Date.parse(e.start) > Date.now())).toHaveLength(1);
    expect(course.length).toBeLessThanOrEqual(2);
    expect(await search('')).toEqual([]);
    for (const e of [...(await search('zoe')), course[0]!])
      expect((await api('POST', '/api/events/delete', { target: targetOf(e), tz: TZ })).status).toBe(200);
    expect(rad.file()).toEqual([]);
  });
  it('avvisa prima di un appuntamento, una volta sola e solo se lo si vuole', async () => {
    const phone = {
      endpoint: 'https://push.example.com/calendario',
      keys: {
        p256dh: 'BNcRdreALRFXTkOOUHK1EtK2wtaz5Ry4YfYCA_0QTpQtUbVlUls0VJXg7A8u-Ts1XbjhazAkj7I99e8QcYP7DkM',
        auth: 'tBHItJI5svbpez7KI4CCXg',
      },
    };
    expect((await api('POST', '/api/push/subscriptions', phone)).status).toBe(200);
    const create = async (t: string, minutes: number) =>
      expect(
        (
          await api('POST', '/api/events', {
            calendarId: job,
            event: ev(
              t,
              new Date(Date.now() + minutes * 60_000 + 3000).toISOString(),
              new Date(Date.now() + (minutes + 30) * 60_000).toISOString(),
              { reminders: [minutes] },
            ),
          })
        ).status,
      ).toBe(200);
    const arrived = (t: string) => ctx.pushes.filter((s) => JSON.stringify(s).includes(t));
    // An app that shows them says so; an older one couldn't turn them off, and isn't told.
    const c = new AbortController();
    const line = async (q = '') => {
      const r = await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/notifications${q}`, {
        headers: { cookie, 'x-posta': '1' },
        signal: c.signal,
      });
      const l = { said: '' };
      void (async () => {
        for await (const p of r.body!) l.said += Buffer.from(p).toString();
      })().catch(() => undefined);
      return l;
    };
    const before = Date.now() - 1000;
    const [previous, latest] = [await line(), await line('?appuntamenti=1')];
    await create('Treno', 15);
    for (let i = 0; i < 60 && !arrived('Treno').length; i++) await new Promise((r) => setTimeout(r, 250));
    expect(JSON.stringify(arrived('Treno'))).toContain('fra 15 minuti');
    const { preferences } = (await api('GET', '/api/me')).json;
    expect(preferences.calendarAlerts).toMatchObject({
      enabled: true,
      content: 'full',
      timed: [30],
      allDay: [900],
      forAll: false,
      muted: [],
      lateMinutes: 15,
      refreshMinutes: 10,
    });
    const alerts = (other: object) =>
      api('PUT', '/api/preferences', { ...preferences, calendarAlerts: { ...preferences.calendarAlerts, ...other } });
    expect((await alerts({ refreshMinutes: 1 })).status).toBe(400);
    expect((await alerts({ enabled: false })).status).toBe(200);
    // An app that doesn't know them saves the other preferences: these stay.
    const { calendarAlerts: _, ...old } = preferences;
    expect((await api('PUT', '/api/preferences', old)).json.calendarAlerts.enabled).toBe(false);
    await create('Aereo', 5);
    await new Promise((r) => setTimeout(r, 6000));
    expect(arrived('Aereo')).toEqual([]);
    expect(arrived('Treno')).toHaveLength(1);
    // Whoever reconnects gets what was missed, by the same rule.
    const [oldLine, newLine] = [await line(`?da=${before}`), await line(`?da=${before}&appuntamenti=1`)];
    await new Promise((r) => setTimeout(r, 500));
    c.abort();
    for (const l of [previous, latest, oldLine, newLine]) expect(l.said).toContain('pronto');
    expect([previous, latest, oldLine, newLine].map((l) => l.said.split('"Treno"').length - 1)).toEqual([0, 1, 0, 1]);
    expect(latest.said).toContain('"event":true');
    expect(latest.said).not.toContain('Aereo');
    expect((await alerts({ enabled: true, muted: [job] })).status).toBe(200);
    await create('Nave', 10);
    await new Promise((r) => setTimeout(r, 6000));
    expect(arrived('Nave')).toEqual([]);
    const today = [
      new Date(Date.now() - 86_400_000).toISOString(),
      new Date(Date.now() + 86_400_000).toISOString(),
    ] as const;
    for (const e of (await events(...today)).events)
      expect((await api('POST', '/api/events/delete', { target: targetOf(e), tz: TZ })).status).toBe(200);
  });
  it('cerca un luogo una volta sola, e senza risposta lo dice', async () => {
    const search = (q: string) => api('GET', `/api/places?${new URLSearchParams({ q })}`);
    expect((await search('co')).json).toEqual({ available: true, places: [] });
    expect(asked).toHaveLength(0);
    const r = await search('colosseo  roma');
    expect(r.json).toEqual({
      available: true,
      places: [
        {
          title: 'Colosseo',
          detail: 'Piazza del Colosseo, 00184 Roma, Italia',
          address: 'Colosseo, Piazza del Colosseo, 00184 Roma, Italia',
        },
      ],
    });
    expect((await search('Colosseo Roma')).json).toEqual(r.json);
    expect(asked.map((u) => u.searchParams.get('q'))).toEqual(['colosseo roma']);
    expect((await search('guasto')).status).toBe(502);
    expect((await search('x'.repeat(201))).status).toBe(400);
  });
});
