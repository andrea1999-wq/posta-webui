import { useSyncExternalStore } from 'react';
import type { Me } from '../../../shared/types';
import { listen, offlineOn, offlineWait, owner, say, setOn, setOwner } from './settings';
import { forget, look, now, write } from './store';

let away = false;
/** The server didn't answer: what is shown is the copy. */
export const isAway = (): boolean => away;
export const useAway = (): boolean => useSyncExternalStore(listen, isAway, () => false);
const change = (v: boolean) => {
  if (away === v) return;
  away = v;
  say();
};
/** Any answer from the server itself. */
export const arrived = (): void => change(false);
const lost = (): void => change(true);

export async function turnOffline(on: boolean): Promise<void> {
  if (!on) away = false;
  setOn(on);
  if (!on) await forget();
}

/** The server isn't there, or whoever stands before it says so. */
export const isAbsent = (e: unknown): boolean => e instanceof TypeError || (e as { absent?: boolean } | null)?.absent === true;
/** The server is there, but the mailbox's own service isn't. */
const isProviderDown = (e: unknown): boolean => [502, 504].includes((e as { status?: number } | null)?.status ?? 0);
const wait = (ms: number) => new Promise<void>((ok) => setTimeout(ok, ms));
/** `away`: how long it is waited for when already known to be away. `again`: before the second try. */
export const TIMES = { away: 1_500, again: 800, second: 1_000 };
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
  const slow = away ? TIMES.away : !late && (takesLong || Date.now() < patient) ? 0 : offlineWait() * TIMES.second;
  let given = false;
  const failed = asked.catch(async (e: unknown): Promise<T> => {
    if (given || !(isAbsent(e) || isProviderDown(e))) throw e;
    const c = await copy();
    if (c === undefined) throw e;
    if (isAbsent(e)) lost();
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
  const mine = now();
  return orCopy(async () => {
    const v = await ask();
    if (offlineOn() && !(v as { stale?: boolean } | null)?.stale) void write(mine, 'answers', [[path, v]]);
    return v;
  }, () => look<T>('answers', path));
}

/** Who is signed in. Someone else's mail is never shown to them. */
export function whoAmI(ask: () => Promise<Me>): Promise<Me> {
  return orCopy(async () => {
    try {
      const me = await ask();
      if (offlineOn()) {
        if ((owner() ?? me.id) !== me.id) await forget();
        setOwner(me.id);
        void write(now(), 'answers', [['/api/me', me]]);
      }
      return me;
    } catch (e) {
      if ((e as { status?: number }).status === 401 && offlineOn()) await forget();
      throw e;
    }
  }, () => look<Me>('answers', '/api/me'));
}
