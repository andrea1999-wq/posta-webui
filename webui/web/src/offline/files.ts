import { keyOf } from './store';

/**
 * Attachments already opened, and the files of the page itself: both are served by the service worker (public/sw.js),
 * which also puts the attachments here. The same names are written there.
 */
export const SHELL = 'posta-app';
export const FILES = 'posta-files';
const hasCaches = () => typeof caches !== 'undefined';

export interface KeptFile {
  url: string;
  /** The message it belongs to. */ message: string;
  size: number;
  /** Last opened. */ at: number;
}

/** From now on the service worker keeps what is opened. */
export const openFiles = async (): Promise<void> => void (hasCaches() && (await caches.open(FILES)));
export async function closeFiles(): Promise<void> {
  if (hasCaches()) await Promise.all([caches.delete(FILES), caches.delete(SHELL)]);
}
export async function keptFiles(): Promise<KeptFile[]> {
  if (!hasCaches() || !(await caches.has(FILES))) return [];
  const c = await caches.open(FILES);
  return Promise.all(
    (await c.keys()).map(async ({ url }) => {
      const h = (await c.match(url))?.headers;
      const q = new URL(url).searchParams;
      const [accountId, folder, uidValidity, uid] = ['accountId', 'folder', 'uidValidity', 'uid'].map(
        (k) => q.get(k) ?? '',
      );
      return {
        url,
        message: keyOf({ accountId: accountId!, folder: folder!, uidValidity: uidValidity!, uid: Number(uid) }),
        size: Number(h?.get('x-kept-size')) || 0,
        at: Number(h?.get('x-kept-at')) || 0,
      };
    }),
  );
}
export async function dropFiles(urls: string[]): Promise<void> {
  if (!urls.length || !hasCaches() || !(await caches.has(FILES))) return;
  const c = await caches.open(FILES);
  await Promise.all(urls.map((u) => c.delete(u)));
}
