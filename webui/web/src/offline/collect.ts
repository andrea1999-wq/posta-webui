import type { AccountFolders, MessageRef, MessageSummary } from '../../../shared/types';
import { api, ApiError } from '../core/api';
import { SENT } from '../core/routing';
import { pecOriginal } from '../reading/pec';
import { isAbsent, isAway } from './connection';
import { dropFiles, keptFiles, openFiles } from './files';
import { rememberRows, tooOld } from './lists';
import { rememberBody } from './messages';
import { keepPage } from './page';
import { roomLeft, trim } from './room';
import { canKeep, cutoff, MINUTES, offlineRoom } from './settings';
import { dropBodies, dropMessages, readAll, copyStore, keyOf, currentAge } from './store';

/** A little less than between two rounds, or every other one would read only the first page. */
const WHOLE = (MINUTES - 5) * 60_000;
const pause = (ms: number) => new Promise<void>((ok) => setTimeout(ok, ms));
const quiet = (e: unknown) => console.info('offline copy', e);
/** The browser was told to save data: only what one opens is kept. */
export const savesData = (): boolean => !!(navigator as { connection?: { saveData?: boolean } }).connection?.saveData;

let running: Promise<void> | null = null;
/** When all the pages were last read, and not only the first. */
let whole = 0;

/** In the background: the lists of the last days, then the messages still missing, then the page itself. `all`: from the start, also if it was done a moment ago. */
export function collect(all = false): Promise<void> {
  if (!canKeep() || isAway()) return Promise.resolve();
  if (all) whole = 0;
  else if (running) return running;
  const thisRun: Promise<void> = (running ?? Promise.resolve())
    // One window at a time.
    .then(() =>
      navigator.locks
        ? navigator.locks.request('posta-offline', { ifAvailable: true }, (l) => (l ? round() : undefined))
        : round(),
    )
    .catch(quiet)
    .then(() => {
      if (running === thisRun) running = null;
    });
  return (running = thisRun);
}

async function round(): Promise<void> {
  const age = currentAge();
  const go = () => {
    if (age !== currentAge() || !canKeep() || isAway()) throw new Error('stopped');
  };
  await openFiles();
  await keepPage().catch(quiet);
  go();
  await api.me();
  const folders = await api.folders();
  await Promise.all([
    api.accounts(),
    api.topics().catch(quiet),
    api.starredUnread().catch(quiet),
    api.calendars().catch(quiet),
  ]);
  go();
  const day = cutoff();
  if (Date.now() - whole > WHOLE) {
    const well = [await collectFolder('INBOX', folders, day, go), await collectFolder(SENT, folders, day, go)].every(
      Boolean,
    );
    whole = well ? Date.now() : 0;
  } else await rememberRows(await api.messagesToKeep('INBOX', null), age, true);
  go();
  const rows = await readAll<MessageSummary>('rows');
  await dropMessages(rows.filter((m) => tooOld(m, day)).map(keyOf));
  const alive = rows.filter((m) => !tooOld(m, day)).sort((a, b) => b.arrived - a.arrived);
  const known = new Set(alive.map(keyOf));
  const have = new Set(await copyStore().keys('bodies'));
  await dropBodies([...have].filter((k) => !known.has(k)));
  await dropFiles((await keptFiles()).filter((f) => !known.has(f.message)).map((f) => f.url));
  await trim();
  if (!savesData())
    await bodies(
      alive.filter((m) => !have.has(keyOf(m))),
      age,
      go,
    );
}

/** All the pages, back to the day; what the server no longer has there goes from here too. */
async function collectFolder(folder: string, folders: AccountFolders[], day: number, go: () => void): Promise<boolean> {
  const age = currentAge();
  const start = await copyStore().keys('rows');
  const seen = new Set<string>();
  const failed = new Set<string>();
  let cursor: string | null = null;
  do {
    const r = await api.messagesToKeep(folder, cursor);
    go();
    if (r.reset || r.stale) return false;
    await rememberRows(r, age, folder === 'INBOX');
    for (const id of [...r.errors.map((e) => e.accountId), ...(r.pending ?? [])]) failed.add(id);
    r.messages.forEach((m) => seen.add(keyOf(m)));
    cursor = r.messages.length && r.messages.every((m) => tooOld(m, day)) ? null : r.cursor;
  } while (cursor);
  const here = folders
    .filter((a) => !failed.has(a.accountId))
    .flatMap((a) =>
      a.folders
        .filter((f) => (folder === 'INBOX' ? f.path === 'INBOX' : f.specialUse === 'sent'))
        .map((f) => `${a.accountId}|${f.path}|`),
    );
  // Only among those already here when it began: one arrived meanwhile isn't missing, it is new.
  await dropMessages(start.filter((k) => !seen.has(k) && here.some((p) => k.startsWith(p))));
  return !failed.size;
}

/** The newest first, until the room chosen in the settings is almost full. */
async function bodies(missing: MessageRef[], age: number, go: () => void): Promise<void> {
  let bad = 0;
  for (const [i, r] of missing.entries()) {
    go();
    if (i % 20 === 0 && (await roomLeft()) < offlineRoom() / 50) return;
    try {
      const d = await api.messageToKeep(r);
      const inside = pecOriginal(d);
      const original = inside && (await api.attachedMessage(api.attachmentUrl(r, inside), false));
      await rememberBody(r, original ? { ...d, original } : d, age);
      bad = 0;
    } catch (e) {
      if (isAbsent(e) || (e instanceof ApiError && e.status === 401)) return;
      if (e instanceof ApiError && (e.stale || e.status === 404)) await dropMessages([keyOf(r)]);
      else if (++bad > 5) return;
    }
    // Slowly: whoever is reading comes first.
    await pause(120);
  }
}
