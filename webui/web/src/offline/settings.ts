import { useSyncExternalStore } from 'react';
import { IOS_HOME } from '../core/ios';

/**
 * The mail of the last days kept in this browser, to be read when the server can't be reached. Each device
 * decides for itself, so the choices stay in the browser too; on iPhone and iPad opened from the Home Screen it's on from the start. Everything goes away on signing out.
 */
const KEY = { on: 'posta-offline', days: 'posta-offline-days', room: 'posta-offline-mb', every: 'posta-offline-minutes', wait: 'posta-offline-wait', at: 'posta-offline-at', who: 'posta-offline-who' };
/** What each number may be, and what it is until chosen. */
export const DAYS = { min: 1, max: 365, usual: 90 };
export const ROOM_MB = { min: 50, max: 5000, usual: 500 };
export const MINUTES = [5, 10, 30, 60];
export const SECONDS = [3, 5, 10, 20];

const read = (k: string) => (typeof localStorage === 'undefined' ? null : localStorage.getItem(k));
const number = (k: string, { min, max, usual }: typeof DAYS) => {
  const n = Number(read(k));
  return n >= min && n <= max ? Math.round(n) : usual;
};
export const canKeep = (): boolean => typeof indexedDB !== 'undefined' && typeof window !== 'undefined' && window.isSecureContext;
export const offlineOn = (): boolean => canKeep() && (read(KEY.on) ? read(KEY.on) === '1' : IOS_HOME);
export const offlineDays = (): number => number(KEY.days, DAYS);
export const offlineRoom = (): number => number(KEY.room, ROOM_MB) * 1024 * 1024;
const oneOf = (k: string, l: number[], usual: number) => (l.includes(Number(read(k))) ? Number(read(k)) : usual);
export const offlineMinutes = (): number => oneOf(KEY.every, MINUTES, 10);
/** How long the server has before the copy is shown in its place. */
export const offlineWait = (): number => oneOf(KEY.wait, SECONDS, 5);
/** Older than this isn't kept. */
export const cutoff = (): number => Date.now() - offlineDays() * 86_400_000;

/** When the server last answered with the inbox. */
export const updatedAt = (): number => Number(read(KEY.at)) || 0;
export const updatedNow = (): void => localStorage.setItem(KEY.at, String(Date.now()));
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
const set = (k: string, v: number) => {
  localStorage.setItem(k, String(v));
  say();
};
export const setOn = (on: boolean): void => set(KEY.on, on ? 1 : 0);
export const setDays = (n: number): void => set(KEY.days, n);
export const setRoom = (mb: number): void => set(KEY.room, mb);
export const setMinutes = (n: number): void => set(KEY.every, n);
export const setWait = (n: number): void => set(KEY.wait, n);

export const useOffline = (): boolean => useSyncExternalStore(listen, offlineOn, () => false);
export const useOfflineDays = (): number => useSyncExternalStore(listen, offlineDays, () => DAYS.usual);
export const useOfflineRoom = (): number => useSyncExternalStore(listen, () => offlineRoom() / 1024 / 1024, () => ROOM_MB.usual);
export const useOfflineMinutes = (): number => useSyncExternalStore(listen, offlineMinutes, () => 10);
export const useOfflineWait = (): number => useSyncExternalStore(listen, offlineWait, () => 5);
