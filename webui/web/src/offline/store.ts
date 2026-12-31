import type { MessageRef } from '../../../shared/types';
import { canKeep, forgetOwner } from './settings';
import { closeFiles } from './files';

/** answers: by address. rows: list rows, by message. bodies: messages, and sizes: how much each one takes. */
export type Part = 'answers' | 'rows' | 'bodies' | 'sizes';
export interface Size {
  size: number;
  /** The date of the message: the oldest go first. */ at: number;
}
export interface Store {
  get(p: Part, k: string): Promise<unknown>;
  all(p: Part): Promise<unknown[]>;
  keys(p: Part): Promise<string[]>;
  put(p: Part, l: [string, unknown][]): Promise<void>;
  del(p: Part, l: string[]): Promise<void>;
  clear(): Promise<void>;
}
const PARTS: Part[] = ['answers', 'rows', 'bodies', 'sizes'];
function browserStore(): Store {
  let opening: Promise<IDBDatabase> | null = null;
  const open = () =>
    (opening ??= new Promise<IDBDatabase>((ok, no) => {
      const r = indexedDB.open('posta-offline', 1);
      r.onupgradeneeded = () => PARTS.forEach((p) => r.result.createObjectStore(p));
      r.onsuccess = () => {
        // iOS closes it when the page sleeps for long: the next request opens it again.
        r.result.onclose = r.result.onversionchange = () => {
          r.result.close();
          opening = null;
        };
        ok(r.result);
      };
      r.onerror = () => {
        opening = null;
        no(r.error);
      };
    }));
  const run = async <T>(
    p: Part | Part[],
    mode: IDBTransactionMode,
    f: (t: IDBTransaction) => IDBRequest<T> | void,
  ): Promise<T> => {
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
export const copyStore = (): Store => (store ??= browserStore());
/** For the tests. */
export const useStore = (s: Store | null): void => {
  store = s;
};

/** What was asked before signing out must not be written after: whoever writes compares this. */
let age = 0;
export const currentAge = (): number => age;
const quietly = (p: Promise<unknown>) => p.catch((e: unknown) => console.warn('offline copy', e));
export const write = (startAge: number, p: Part, l: [string, unknown][]) =>
  startAge === age && l.length ? quietly(copyStore().put(p, l)) : undefined;
export const readOne = <T>(p: Part, k: string): Promise<T | undefined> =>
  copyStore()
    .get(p, k)
    .then(
      (v) => v as T | undefined,
      () => undefined,
    );
export const readAll = <T>(p: Part): Promise<T[]> =>
  copyStore()
    .all(p)
    .then(
      (l) => l as T[],
      () => [],
    );
export const keyOf = (r: MessageRef): string => `${r.accountId}|${r.folder}|${r.uidValidity}|${r.uid}`;

export async function dropBodies(keys: string[]): Promise<void> {
  if (keys.length)
    await Promise.all([quietly(copyStore().del('bodies', keys)), quietly(copyStore().del('sizes', keys))]);
}
/** Moved or deleted: not to be seen again without the server. */
export async function dropMessages(keys: string[]): Promise<void> {
  if (keys.length) await Promise.all([quietly(copyStore().del('rows', keys)), dropBodies(keys)]);
}
/** Nothing stays: neither the mail nor the page kept to open without the server. */
export async function forget(): Promise<void> {
  age++;
  if (typeof localStorage !== 'undefined') forgetOwner();
  if (canKeep() || store) await quietly(copyStore().clear());
  await quietly(closeFiles());
}
