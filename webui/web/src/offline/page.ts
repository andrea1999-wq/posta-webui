import { SHELL } from './files';
import { currentAge } from './store';

/** The files of the page itself (offline.json, written by the build), so that the service worker can open it without the server. */
export async function keepPage(): Promise<void> {
  if (typeof caches === 'undefined' || !navigator.serviceWorker) return;
  const res = await fetch('/offline.json', { cache: 'no-store' });
  if (!res.ok || !res.headers.get('content-type')?.includes('json')) return;
  const files = (await res.json()) as string[];
  const age = currentAge();
  const c = await caches.open(SHELL);
  const have = new Set((await c.keys()).map((r) => new URL(r.url).pathname));
  // The new files first and the page that asks for them last: it never opens half of one version and half of another.
  await c.addAll(files.filter((f) => !have.has(f)));
  const page = await fetch('/', { cache: 'no-store', headers: { accept: 'text/html' } });
  if (page.ok && !page.redirected) await c.put('/', page);
  for (const f of have) if (f !== '/' && !files.includes(f)) await c.delete(f);
  if (age !== currentAge()) await caches.delete(SHELL);
}
