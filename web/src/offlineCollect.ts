import type { AccountFolders, MessageRef } from '../../shared/types';
import { api, ApiError } from './api';
import { pecOriginal } from './components/Eml';
import { cutoff, dropRows, isAbsent, isAway, kept, keyOf, now, offlineOn, rememberBody, rememberRows, SHELL, tooOld } from './offline';
import { INVIATI } from './routing';

/** Beyond this no more messages are fetched. */
const ROOM = 400 << 20;
/** Where the browser says to save data, at most these at a time. */
const FEW = 40;
const HOUR = 3_600_000;
const pause = (ms: number) => new Promise<void>((ok) => setTimeout(ok, ms));

let running: Promise<void> | null = null;
let whole = 0;
let last = 0;

/** In the background: the lists of the last days, then the messages still missing, then the page itself. `now`: also if it was done a moment ago. */
export function collect(how: 'now' | 'news' | 'round' = 'round'): Promise<void> {
  if (!offlineOn() || isAway()) return Promise.resolve();
  if (how === 'now') whole = 0;
  else if (running || (how === 'round' && Date.now() - last < 120_000)) return running ?? Promise.resolve();
  const before = running ?? Promise.resolve();
  const mine: Promise<void> = before
    .then(() => (navigator.locks ? navigator.locks.request('posta-offline', { ifAvailable: true }, (l) => (l ? round() : undefined)) : round()))
    .catch((e: unknown) => console.info('offline copy', e))
    .then(() => { last = Date.now(); if (running === mine) running = null; });
  return (running = mine);
}

class Changed extends Error {}
async function round(): Promise<void> {
  const age = now();
  const go = () => { if (age !== now() || !offlineOn() || isAway()) throw new Changed('stopped'); };
  await keepPage().catch((e: unknown) => console.info('offline page', e));
  go();
  const me = await api.me();
  const folders = await api.folders();
  await Promise.all([api.accounts(), api.topics().catch(() => null), api.starredUnread().catch(() => null)]);
  go();
  const day = cutoff();
  if (Date.now() - whole > HOUR) {
    const well = [await readAll('INBOX', folders, day, go), await readAll(INVIATI, folders, day, go)].every(Boolean);
    whole = Date.now() - (well ? 0 : 0.75 * HOUR);
  } else await rememberRows(await api.messagesToKeep('INBOX', null), age, true);
  go();
  const rows = (await kept().all('rows')) as Parameters<typeof tooOld>[0][];
  await dropRows(rows.filter((m) => tooOld(m, day)).map(keyOf));
  const alive = rows.filter((m) => !tooOld(m, day)).sort((a, b) => b.arrived - a.arrived);
  const known = new Set(alive.map(keyOf));
  const have = await kept().keys('bodies');
  await kept().del('bodies', have.filter((k) => !known.has(k.split('\n')[0]!)));
  // An older server has no way to hand them out without taking them as opened.
  if (me.offline) await bodies(alive.filter((m) => !have.includes(keyOf(m))), age, go);
}

/** All the pages, back to the day; what the server no longer has there goes from here too. */
async function readAll(folder: string, folders: AccountFolders[], day: number, go: () => void): Promise<boolean> {
  const age = now();
  const start = await kept().keys('rows');
  const seen = new Set<string>();
  const failed = new Set<string>();
  let cursor: string | null = null;
  for (let pages = 0; ; pages++) {
    if (pages > 60) return false;
    const r = await api.messagesToKeep(folder, cursor);
    go();
    if (r.reset || r.stale) return false;
    await rememberRows(r, age, folder === 'INBOX');
    r.errors.forEach((e) => failed.add(e.accountId));
    r.pending?.forEach((a) => failed.add(a));
    r.messages.forEach((m) => seen.add(keyOf(m)));
    cursor = r.cursor;
    if (!cursor || (r.messages.length && r.messages.every((m) => tooOld(m, day)))) break;
  }
  const here = new Set(folders.filter((a) => !failed.has(a.accountId)).flatMap((a) => a.folders.filter((f) => (folder === 'INBOX' ? f.path === 'INBOX' : f.specialUse === 'sent')).map((f) => `${a.accountId}|${f.path}|`)));
  // Only among those already here when it began: one arrived meanwhile isn't missing, it is new.
  await dropRows(start.filter((k) => !seen.has(k) && [...here].some((p) => k.startsWith(p))));
  return !failed.size;
}

async function bodies(missing: MessageRef[], age: number, go: () => void): Promise<void> {
  const few = !!(navigator as { connection?: { saveData?: boolean } }).connection?.saveData;
  let bad = 0;
  for (const [i, r] of missing.entries()) {
    go();
    if (few && i >= FEW) return;
    if (i % 50 === 0 && ((await navigator.storage?.estimate?.().catch(() => null))?.usage ?? 0) > ROOM) return;
    try {
      const d = await api.messageToKeep(r);
      await rememberBody(r, d, age);
      const envelope = pecOriginal(d);
      // Certified mail: what matters is the message inside the envelope.
      if (envelope) await api.eml(r, envelope, [], false).catch(() => null);
      bad = 0;
    } catch (e) {
      if (isAbsent(e) || (e instanceof ApiError && e.status === 401)) return;
      if (e instanceof ApiError && (e.stale || e.status === 404)) await dropRows([keyOf(r)]);
      else if (++bad > 5) return;
    }
    await pause(120);
  }
}

/** The files of the page itself (offline.json, written by the build), so that sw.js can open it without the server. */
export async function keepPage(): Promise<void> {
  if (typeof caches === 'undefined' || !navigator.serviceWorker) return;
  const res = await fetch('/offline.json', { cache: 'no-store' });
  if (!res.ok || !res.headers.get('content-type')?.includes('json')) return;
  const files = (await res.json()) as string[];
  const age = now();
  const c = await caches.open(SHELL);
  const have = new Set((await c.keys()).map((r) => new URL(r.url).pathname));
  // The new files first and the page that asks for them last: it never opens half of one version and half of another.
  for (const f of files) if (!have.has(f)) await c.add(f);
  const page = await fetch('/', { cache: 'no-store', headers: { accept: 'text/html' } });
  if (page.ok && !page.redirected) await c.put('/', page);
  for (const f of have) if (f !== '/' && !files.includes(f)) await c.delete(f);
  if (age !== now()) await caches.delete(SHELL);
}
