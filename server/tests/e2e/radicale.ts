import { spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { expect } from 'vitest';
import type { CalendarEvent } from '../../../webui/shared/types.js';
import type { Engine } from './engine.js';
import { listen } from './fake-oauth.js';

/** A real CalDAV server (Radicale: the RADICALE variable is the folder where it's installed) with the calendars of "anna". */
export const RADICALE = process.env.RADICALE;
export const PW = 'segreta-di-anna';
export const TZ = 'Europe/Berlin';

export async function startRadicale() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'posta-radicale-'));
  fs.writeFileSync(path.join(dir, 'utenti'), `anna:${PW}\n`);
  // The system picks a free port: at random, now and then it was already taken.
  const probe = http.createServer();
  const port = await listen(probe);
  await new Promise((ok) => probe.close(ok));
  const base = `http://127.0.0.1:${port}`;
  const rad = spawn(
    'python3',
    [
      '-m',
      'radicale',
      '--server-hosts',
      `127.0.0.1:${port}`,
      '--auth-type',
      'htpasswd',
      '--auth-htpasswd-filename',
      path.join(dir, 'utenti'),
      '--auth-htpasswd-encryption',
      'plain',
      '--auth-delay',
      '0',
      '--storage-filesystem-folder',
      path.join(dir, 'dati'),
    ],
    { cwd: dir, env: { ...process.env, PYTHONPATH: RADICALE }, stdio: 'ignore' },
  );
  for (
    let i = 0;
    !(await fetch(base).then(
      () => true,
      () => false,
    ));
    i++
  ) {
    if (i > 100) throw new Error('Radicale non parte');
    await new Promise((r) => setTimeout(r, 100));
  }
  const dav = (method: string, url: string, body?: string) =>
    fetch(base + url, {
      method: method,
      headers: {
        authorization: `Basic ${Buffer.from(`anna:${PW}`).toString('base64')}`,
        'content-type': 'application/xml',
      },
      body: body,
    });
  const mk = (n: string, name: string, color: string, comp: string) =>
    dav(
      'MKCALENDAR',
      `/anna/${n}/`,
      `<?xml version="1.0"?><C:mkcalendar xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:A="http://apple.com/ns/ical/"><D:set><D:prop><D:displayname>${name}</D:displayname><A:calendar-color>${color}</A:calendar-color><C:supported-calendar-component-set><C:comp name="${comp}"/></C:supported-calendar-component-set></D:prop></D:set></C:mkcalendar>`,
    );
  expect((await mk('lavoro', 'Lavoro &amp; altro', '#FF8800ff', 'VEVENT')).status).toBe(201);
  expect((await mk('spesa', 'Spesa', '#00ff00', 'VTODO')).status).toBe(201);
  const job = path.join(dir, 'dati/collection-root/anna/lavoro');
  return {
    base,
    dav,
    /** The events of the calendar "lavoro", as they are on disk. */
    file: () =>
      fs
        .readdirSync(job)
        .filter((f) => f.endsWith('.ics'))
        .map((f) => fs.readFileSync(path.join(job, f), 'utf8')),
    /** It stops answering. */
    stop: async () => {
      rad.kill('SIGKILL');
      if (rad.exitCode === null && rad.signalCode === null) await once(rad, 'exit');
    },
    close: () => {
      rad.kill('SIGKILL');
      fs.rmSync(dir, { recursive: true, force: true });
    },
  };
}

/** Calls to the API as one user, and what the tests of the calendars ask most. */
export function caller(ctx: Engine, cookie: string) {
  const api = async (method: string, url: string, body?: unknown, c = cookie) => {
    const r = await ctx.inject({
      method,
      url,
      headers: { cookie: c, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
      payload: body === undefined ? undefined : JSON.stringify(body),
    });
    return { status: r.statusCode, json: JSON.parse(r.body) };
  };
  const events = async (from = '2026-06-01T00:00:00Z', to = '2026-07-01T00:00:00Z') => {
    const r = await api('GET', `/api/events?${new URLSearchParams({ from, to, tz: TZ })}`);
    expect(r.status, JSON.stringify(r.json)).toBe(200);
    return r.json as { events: CalendarEvent[]; errors: { error: string }[] };
  };
  return { api, events };
}
export const targetOf = (e: CalendarEvent) => ({
  calendarId: e.calendarId,
  href: e.href,
  etag: e.etag,
  recurrenceId: e.recurrenceId,
  occurrence: e.start,
});
export const ev = (title: string, start: string, end: string, other = {}) => ({
  title,
  start,
  end,
  allDay: start.length === 10,
  tz: TZ,
  location: '',
  description: '',
  ...other,
});
