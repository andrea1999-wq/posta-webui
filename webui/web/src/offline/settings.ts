import { useSyncExternalStore } from 'react';

/**
 * The mail of the last days kept in this browser, to be read when the server can't be reached. It is always on: each device
 * only decides how much room it takes, so the choice stays in the browser too. Everything goes away on signing out.
 */
const KEY = { room: 'posta-offline-mb', at: 'posta-offline-at', who: 'posta-offline-who' };
/** What the room may be, and what it is until chosen. */
export const ROOM_MB = { min: 50, max: 5120, usual: 1024 };
const DAYS = 90;
/** How often the copy is brought up to date. */
export const MINUTES = 60;
/** How long the server has before the copy is shown in its place, in seconds. */
export const WAIT = 5;

const read = (k: string) => (typeof localStorage === 'undefined' ? null : localStorage.getItem(k));
export const canKeep = (): boolean =>
  typeof indexedDB !== 'undefined' && typeof window !== 'undefined' && window.isSecureContext;
export const offlineRoom = (): number => {
  const n = Number(read(KEY.room));
  return (n >= ROOM_MB.min && n <= ROOM_MB.max ? Math.round(n) : ROOM_MB.usual) * 1024 * 1024;
};
/** Older than this isn't kept. */
export const cutoff = (): number => Date.now() - DAYS * 86_400_000;

/** When the server last answered with the inbox. */
export const updatedAt = (): number => Number(read(KEY.at)) || 0;
export const markUpdated = (): void => localStorage.setItem(KEY.at, String(Date.now()));
/** Whose mail it is. */
export const owner = (): string | null => read(KEY.who);
export const setOwner = (id: string): void => localStorage.setItem(KEY.who, id);
export const forgetOwner = (): void => [KEY.at, KEY.who].forEach((k) => localStorage.removeItem(k));

const listeners = new Set<() => void>();
/** Tells the page that something here, or the connection, changed. */
export const say = (): void => listeners.forEach((f) => f());
export const listen = (f: () => void) => {
  listeners.add(f);
  return () => void listeners.delete(f);
};
export const setRoom = (mb: number): void => {
  localStorage.setItem(KEY.room, String(mb));
  say();
};
export const useOfflineRoom = (): number =>
  useSyncExternalStore(
    listen,
    () => offlineRoom() / 1024 / 1024,
    () => ROOM_MB.usual,
  );
