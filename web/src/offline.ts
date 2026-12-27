import { useSyncExternalStore } from 'react';
import type { AccountFolders, ListResponse, Me, MessageAction, MessageDetail, MessageRef, MessageSummary } from '../../shared/types';
import { type Filtro, senza, valoreDi } from './filters';
import { IOS_HOME } from './ios';
import { categoriaDi, usoUnica } from './routing';

/**
 * The mail of the last days kept in this browser, to be read when the server can't be reached. On iPhone and iPad opened
 * from the Home Screen it is on from the start, elsewhere one turns it on. It goes away on signing out, and when the
 * server says the sign-in is no longer valid. What fills it is offlineCollect.ts; what opens the page itself is sw.js.
 */
export const DAYS = [7, 30, 90] as const;
const ON = 'posta-offline', LENGTH = 'posta-offline-days', AT = 'posta-offline-at', WHO = 'posta-offline-who';
/** The files of the page, kept by offlineCollect.ts and served by sw.js: the same name in all three. */
export const SHELL = 'posta-app';
/** A message bigger than this isn't kept. */
export const BIG = 4 << 20;
const DAY = 86_400_000;

const read = (k: string) => (typeof localStorage === 'undefined' ? null : localStorage.getItem(k));
export const canKeep = (): boolean => typeof indexedDB !== 'undefined' && typeof window !== 'undefined' && window.isSecureContext;
export const offlineOn = (): boolean => { const v = read(ON); return canKeep() && (v ? v === '1' : IOS_HOME); };
export const offlineDays = (): number => { const n = Number(read(LENGTH)); return (DAYS as readonly number[]).includes(n) ? n : 30; };
export const cutoff = (): number => Date.now() - offlineDays() * DAY;
/** When the server last answered with the list. */
export const updatedAt = (): number => Number(read(AT)) || 0;

// ---- where it is kept ----------------------------------------------------------------------------

/** answers: by address. rows: list rows, by message. bodies: by message, and what is inside it as "message\nwhat". */
export type Part = 'answers' | 'rows' | 'bodies';
export interface Store {
  get(p: Part, k: string): Promise<unknown>;
  all(p: Part): Promise<unknown[]>;
  keys(p: Part): Promise<string[]>;
  put(p: Part, l: [string, unknown][]): Promise<void>;
  del(p: Part, l: string[]): Promise<void>;
  clear(): Promise<void>;
}
const PARTS: Part[] = ['answers', 'rows', 'bodies'];
function browserStore(): Store {
  let opening: Promise<IDBDatabase> | null = null;
  const open = () => (opening ??= new Promise<IDBDatabase>((ok, no) => {
    const r = indexedDB.open('posta-offline', 1);
    r.onupgradeneeded = () => PARTS.forEach((p) => r.result.createObjectStore(p));
    r.onsuccess = () => {
      // iOS closes it when the page sleeps for long: the next request opens it again.
      r.result.onclose = r.result.onversionchange = () => { r.result.close(); opening = null; };
      ok(r.result);
    };
    r.onerror = () => { opening = null; no(r.error); };
  }));
  const run = async <T,>(p: Part | Part[], mode: IDBTransactionMode, f: (t: IDBTransaction) => IDBRequest<T> | void): Promise<T> => {
    const go = async () => {
      const db = await open();
      return new Promise<T>((ok, no) => {
        const t = db.transaction(p, mode);
        const r = f(t);
        t.oncomplete = () => ok(r ? r.result : (undefined as T));
        t.onerror = t.onabort = () => no(t.error);
      });
    };
    return go().catch((e: unknown) => {
      if (!(e instanceof DOMException) || e.name !== 'InvalidStateError') throw e;
      opening = null;
      return go();
    });
  };
  return {
    get: (p, k) => run(p, 'readonly', (t) => t.objectStore(p).get(k)),
    all: (p) => run(p, 'readonly', (t) => t.objectStore(p).getAll()),
    keys: (p) => run(p, 'readonly', (t) => t.objectStore(p).getAllKeys() as IDBRequest<string[]>),
    put: (p, l) => run<void>(p, 'readwrite', (t) => l.forEach(([k, v]) => t.objectStore(p).put(v, k))),
    del: (p, l) => run<void>(p, 'readwrite', (t) => l.forEach((k) => t.objectStore(p).delete(k))),
    clear: () => run<void>(PARTS, 'readwrite', (t) => PARTS.forEach((p) => t.objectStore(p).clear())),
  };
}
let store: Store | null = null;
export const kept = (): Store => (store ??= browserStore());
/** For the tests. */
export const useStore = (s: Store | null): void => { store = s; };
/** What was asked before signing out must not be written after: whoever writes compares this. */
let age = 0;
export const now = (): number => age;
const quietly = (p: Promise<unknown>) => p.catch((e: unknown) => console.warn('offline copy', e));
const write = (mine: number, p: Part, l: [string, unknown][]) => (mine === age && l.length ? quietly(kept().put(p, l)) : undefined);
const look = async <T,>(p: Part, k: string): Promise<T | undefined> => kept().get(p, k).then((v) => v as T | undefined, () => undefined);

/** Nothing stays: neither the mail nor the page kept to open without the server. */
export async function forget(): Promise<void> {
  age++;
  if (typeof localStorage !== 'undefined') for (const k of [AT, WHO]) localStorage.removeItem(k);
  if (canKeep() || store) await quietly(kept().clear());
  if (typeof caches !== 'undefined') await quietly(caches.delete(SHELL));
}

// ---- with and without the server -----------------------------------------------------------------

let away = false;
const listeners = new Set<() => void>();
const say = () => listeners.forEach((f) => f());
const listen = (f: () => void) => { listeners.add(f); return () => void listeners.delete(f); };
/** The server didn't answer: what is shown is the copy. */
export const isAway = (): boolean => away;
export const useAway = (): boolean => useSyncExternalStore(listen, isAway, () => false);
export const useOffline = (): boolean => useSyncExternalStore(listen, offlineOn, () => false);
export const useOfflineDays = (): number => useSyncExternalStore(listen, offlineDays, () => 30);
/** Any answer from the server itself. */
export function arrived(): void { if (away) { away = false; say(); } }
function lost(): void { if (!away) { away = true; say(); } }

export async function turnOffline(on: boolean): Promise<void> {
  localStorage.setItem(ON, on ? '1' : '0');
  if (!on) { away = false; await forget(); }
  say();
}
export function setOfflineDays(n: number): void { localStorage.setItem(LENGTH, String(n)); say(); }

/** The server isn't there, or whoever stands before it says so. An error with another status is an answer. */
export function isAbsent(e: unknown): boolean {
  const status = (e as { status?: unknown } | null)?.status;
  return typeof status === 'number' ? status >= 502 && status <= 504 : e instanceof TypeError;
}
const wait = (ms: number) => new Promise<void>((ok) => setTimeout(ok, ms));
/** How long the server has before the copy is shown in its place. */
export const TIMES = { lists: 5_000, away: 1_500, message: 3_000, again: 800 };
/** The server is slow, not gone: for a while the lists wait for it. */
let patient = 0;

/**
 * Asks the server; if it isn't there, or takes too long, gives what `copy` finds. Without a copy it is as if this weren't here.
 * `late`: what to do with an answer that comes after the copy was given. With it, slowness alone doesn't count as "no connection".
 * `takesLong`: it is waited for, unless the server is already known to be away.
 */
export async function orCopy<T>(ask: () => Promise<T>, copy: () => Promise<T | undefined>, late?: (v: T) => void, takesLong = false): Promise<T> {
  if (!offlineOn()) return ask();
  // A phone that just woke up often fails the first request.
  const asked = ask().catch(async (e: unknown) => {
    if (!isAbsent(e) || away || (typeof navigator !== 'undefined' && navigator.onLine === false)) throw e;
    await wait(TIMES.again);
    return ask();
  });
  const slow = away ? TIMES.away : late ? TIMES.message : takesLong || Date.now() < patient ? 0 : TIMES.lists;
  let given = false;
  const failed = asked.catch(async (e: unknown): Promise<T> => {
    if (!isAbsent(e)) throw e;
    if (given) throw e;
    const c = await copy();
    if (c === undefined) throw e;
    lost();
    return c;
  });
  if (!slow) return failed;
  const SLOW = Symbol();
  const first = await Promise.race([failed, wait(slow).then(() => SLOW)]);
  if (first !== SLOW) return first as T;
  const c = await copy();
  if (c === undefined) return failed;
  given = true;
  if (!late) lost();
  failed.then((v) => {
    if (late) late(v);
    else patient = Date.now() + 5 * 60_000;
    arrived();
  }, (e: unknown) => { if (late && isAbsent(e)) lost(); });
  return c;
}

/** An answer kept as it is, under its address. */
export function answer<T>(path: string, ask: () => Promise<T>): Promise<T> {
  const mine = age;
  return orCopy(async () => {
    const v = await ask();
    if (offlineOn()) void write(mine, 'answers', [[path, v]]);
    return v;
  }, () => look<T>('answers', path));
}

/** Who is signed in. Someone else's mail is never shown to them. */
export function whoAmI(ask: () => Promise<Me>): Promise<Me> {
  return orCopy(async () => {
    try {
      const me = await ask();
      if (offlineOn()) {
        if ((read(WHO) ?? me.id) !== me.id) await forget();
        localStorage.setItem(WHO, me.id);
        void write(age, 'answers', [['/api/me', me]]);
      }
      return me;
    } catch (e) {
      if ((e as { status?: number }).status === 401 && offlineOn()) await forget();
      throw e;
    }
  }, () => look<Me>('answers', '/api/me'));
}

// ---- lists -----------------------------------------------------------------------------------------

export const keyOf = (r: MessageRef): string => `${r.accountId}|${r.folder}|${r.uidValidity}|${r.uid}`;
const when = (m: MessageSummary) => Date.parse(m.date) || m.arrived;
export const tooOld = (m: MessageSummary, day: number): boolean => when(m) < day;

/** The rows of a list just arrived from the server. */
export function rememberRows(r: ListResponse, mine = age, inbox = false): Promise<unknown> | undefined {
  if (!offlineOn() || r.stale || mine !== age) return undefined;
  const day = cutoff();
  if (inbox) localStorage.setItem(AT, String(Date.now()));
  return write(mine, 'rows', [...r.messages, ...(r.related ?? [])].filter((m) => !tooOld(m, day)).map((m) => [keyOf(m), m]));
}
/** Moved or deleted: not to be seen again without the server. */
export async function dropRows(keys: string[]): Promise<void> {
  if (!keys.length) return;
  const gone = new Set(keys);
  await quietly(kept().del('rows', keys));
  const inside = await kept().keys('bodies').catch((): string[] => []);
  await quietly(kept().del('bodies', inside.filter((k) => gone.has(k.split('\n')[0]!))));
}
/** An action the server carried out. */
export async function acted(refs: MessageRef[], action: MessageAction): Promise<void> {
  if (!offlineOn()) return;
  const mine = age;
  if (action.type !== 'seen' && action.type !== 'flagged') return dropRows(refs.map(keyOf));
  const rows = await Promise.all(refs.map((r) => look<MessageSummary>('rows', keyOf(r))));
  await write(mine, 'rows', rows.flatMap((m) => (m ? [[keyOf(m), { ...m, [action.type]: action.value }] as [string, unknown]] : [])));
}

export interface Selection { accountId: string | null; folder: string }
const PAGE = 100;
/** Cursor of a list made here: the server has never seen it. */
const HERE = 'offline:';
export const isHere = (cursor: string | null): cursor is string => !!cursor?.startsWith(HERE);
const flat = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
const people = (l: { name: string; address: string }[]) => flat(l.map((a) => `${a.name} ${a.address}`).join(' '));
/** 2026-12-01, 1/12/2026 or 1.12.26, as the server reads them (query.rs). */
export function dayOf(s: string | null): number | null {
  const a = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s ?? ''), b = /^(\d{1,2})[./-](\d{1,2})[./-](\d{2}|\d{4})$/.exec(s ?? '');
  const [y, m, d] = a ? [+a[1]!, +a[2]!, +a[3]!] : b ? [+b[3]! + (b[3]!.length === 2 ? 2000 : 0), +b[2]!, +b[1]!] : [0, 0, 0];
  const t = new Date(y, m - 1, d);
  return y && t.getMonth() === m - 1 && t.getDate() === d ? t.getTime() : null;
}
const FILTERS: Filtro[] = ['da', 'a', 'oggetto', 'allegati', 'nonletti', 'stella', 'dopo', 'prima'];

/** The rows of a view, newest first, and the rest of the conversations. `text`: a message's own words, for searching. */
export async function pick(rows: MessageSummary[], folders: AccountFolders[], sel: Selection, q: string, unread: boolean, text: (m: MessageSummary) => Promise<string>): Promise<{ here: MessageSummary[]; others: MessageSummary[] }> {
  const uses = new Map(folders.flatMap((a) => a.folders.map((f) => [`${a.accountId}|${f.path}`, f.specialUse] as const)));
  const use = (m: MessageSummary) => uses.get(`${m.accountId}|${m.folder}`) ?? null;
  const topic = sel.accountId ? undefined : categoriaDi(sel.folder);
  const every = sel.accountId ? undefined : usoUnica(sel.folder);
  const inView = (m: MessageSummary) =>
    sel.accountId ? m.accountId === sel.accountId && m.folder === sel.folder
      : topic ? m.topic === topic
      : every === 'flagged' ? m.flagged
      : every ? use(m) === every
      : m.folder === 'INBOX';
  const f = Object.fromEntries(FILTERS.map((x) => [x, valoreDi(q, x)])) as Record<Filtro, string | null>;
  const words = flat(FILTERS.reduce(senza, q)).split(/\s+/).map((w) => w.replace(/"/g, '')).filter(Boolean);
  const after = dayOf(f.dopo), before = dayOf(f.prima);
  const matches = async (m: MessageSummary) => {
    if ((unread || f.nonletti) && m.seen) return false;
    if (f.stella && !m.flagged) return false;
    if (f.allegati && !m.hasAttachments) return false;
    if (f.da && !people(m.from).includes(flat(f.da))) return false;
    if (f.a && !people(m.to).includes(flat(f.a))) return false;
    if (f.oggetto && !flat(m.subject).includes(flat(f.oggetto))) return false;
    if (after !== null && when(m) < after) return false;
    if (before !== null && when(m) >= before) return false;
    const near = `${flat(`${m.subject} ${m.snippet}`)} ${people(m.from)} ${people(m.to)}`;
    const missing = words.filter((w) => !near.includes(w));
    if (!missing.length) return true;
    const body = flat(await text(m));
    return missing.every((w) => body.includes(w));
  };
  const here: MessageSummary[] = [], others: MessageSummary[] = [];
  for (const m of rows) {
    if (inView(m) && (await matches(m))) here.push(m);
    else if (!['trash', 'junk', 'drafts'].includes(use(m) ?? '')) others.push(m);
  }
  here.sort((a, b) => b.arrived - a.arrived || b.uid - a.uid);
  return { here, others };
}

async function listHere(sel: Selection, cursor: string | null, q: string, unread: boolean): Promise<ListResponse | undefined> {
  // Never collected yet: an empty list would look like an empty mailbox.
  if (!updatedAt()) return undefined;
  // A page of the server's list can't go on from here: the list starts again from the copy (see App.tsx).
  if (cursor && !isHere(cursor)) return { messages: [], related: [], cursor: null, errors: [], reset: false };
  const [rows, folders] = await Promise.all([kept().all('rows').catch(() => []), look<AccountFolders[]>('answers', '/api/folders')]);
  const { here, others } = await pick(rows as MessageSummary[], folders ?? [], sel, q, unread, async (m) => (await look<MessageDetail>('bodies', keyOf(m)))?.text ?? '');
  const from = cursor ? Number(cursor.slice(HERE.length)) : 0;
  return { messages: here.slice(from, from + PAGE), related: from ? [] : others, cursor: here.length > from + PAGE ? HERE + (from + PAGE) : null, errors: [], reset: false };
}
export function list(sel: Selection, cursor: string | null, q: string, unread: boolean, ask: () => Promise<ListResponse>): Promise<ListResponse> {
  if (isHere(cursor)) return listHere(sel, cursor, q, unread).then((l) => l ?? { messages: [], related: [], cursor: null, errors: [], reset: false });
  const mine = age;
  const inbox = !cursor && !q && !unread && sel.folder === 'INBOX';
  // A search in every mailbox takes its time.
  return orCopy(async () => {
    const r = await ask();
    void rememberRows(r, mine, inbox && !r.stale);
    return r;
  }, () => listHere(sel, cursor, q, unread), undefined, !!q);
}

// ---- messages --------------------------------------------------------------------------------------

/** A message shown from its copy: what needs the server isn't offered. */
export type Shown = MessageDetail & { saved?: true };
export function rememberBody(r: MessageRef, d: MessageDetail, mine = age): Promise<unknown> | undefined {
  if (!offlineOn() || (Date.parse(d.date) || 0) < cutoff()) return undefined;
  return write(mine, 'bodies', [[keyOf(r), JSON.stringify(d).length > BIG ? { big: true } : d]]);
}
/** The real one came after its copy was shown. */
export const lateMessages = new Set<(r: MessageRef, d: MessageDetail) => void>();
export function message(r: MessageRef, own: boolean, ask: () => Promise<MessageDetail>): Promise<Shown> {
  const mine = age;
  return orCopy<Shown>(async () => {
    const d = await ask();
    void rememberBody(r, d, mine);
    return d;
  }, async () => {
    const d = await look<MessageDetail & { big?: true }>('bodies', keyOf(r));
    return d && !d.big ? { ...d, saved: true } : undefined;
  }, own ? (d) => lateMessages.forEach((f) => f(r, d)) : undefined);
}
/** Something inside a message, such as the one in a certified envelope. */
export function inside<T>(r: MessageRef, path: string, ask: () => Promise<T>): Promise<T> {
  const mine = age;
  const k = `${keyOf(r)}\n${path}`;
  return orCopy(async () => {
    const v = await ask();
    if (offlineOn() && (await kept().keys('rows').catch((): string[] => [])).includes(keyOf(r))) void write(mine, 'bodies', [[k, v]]);
    return v;
  }, () => look<T>('bodies', k), () => {});
}
