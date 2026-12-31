// Posta service worker: phone/desktop notifications and, for whoever keeps the mail on this device
// (web/src/offline/), opening the page and the attachments when the server can't be reached.
// Without that choice nothing is kept and everything goes to the server.
// The payload formats are built in server/src/alerts/hub/notices.rs.

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

// ---- without the server --------------------------------------------------------------------------
// The names are those of web/src/offline/files.ts. The page's files are put in SHELL by collect.ts, the attachments opened in
// FILES from here. `has` before `open`, always: `open` would create it, and its being there means the choice is on.
const SHELL = 'posta-app';
const FILES = 'posta-files';
const keptIn = async (name) => ((await caches.has(name)) ? caches.open(name) : null);

self.addEventListener('fetch', (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== self.location.origin) return;
  if (url.pathname === '/api/attachment') event.respondWith(attachment(event, url));
  else if (/^\/(api|auth|mcp|i|api-docs|privacy|informazioni)(\/|$)/.test(url.pathname)) return;
  else if (request.mode === 'navigate') event.respondWith(page(request));
  else if (/^\/(assets|icons)\/|^\/(favicon|manifest)/.test(url.pathname))
    event.respondWith(part(request, url.pathname));
});
/** The server's page if it comes soon enough, else the one kept. */
async function page(request) {
  const copy = await (await keptIn(SHELL))?.match('/');
  if (!copy) return fetch(request);
  const answer = fetch(request).then(
    (r) => (r.status >= 502 && r.status <= 504 ? copy : r),
    () => copy,
  );
  return Promise.race([answer, new Promise((ok) => setTimeout(() => ok(copy), 5000))]);
}
/** The names in /assets/ change with what is inside, so the copy is as good; the others may have changed. */
async function part(request, path) {
  const copy = await (await keptIn(SHELL))?.match(path);
  if (!copy) return fetch(request);
  return path.startsWith('/assets/') ? copy : fetch(request).catch(() => copy);
}
/** Always the server's; what arrives is kept, and shown when the server isn't there. */
async function attachment(event, url) {
  const inPage = url.searchParams.get('view') === 'pdf';
  url.searchParams.delete('view');
  const key = url.pathname + url.search;
  try {
    const r = await fetch(event.request);
    if (r.status >= 502 && r.status <= 504) throw r;
    if (r.status === 200 && (await keptIn(FILES))) event.waitUntil(keep(key, r.clone()).catch(() => {}));
    return r;
  } catch (gone) {
    const copy = await (await keptIn(FILES))?.match(key);
    if (copy)
      return inPage
        ? new Response(copy.body, {
            headers: {
              'content-type': 'application/pdf',
              'content-disposition': 'inline',
              'x-content-type-options': 'nosniff',
            },
          })
        : copy;
    if (gone instanceof Response) return gone;
    throw gone;
  }
}
async function keep(key, r) {
  const body = await r.blob();
  const headers = new Headers({ 'x-kept-size': body.size, 'x-kept-at': Date.now() });
  for (const h of ['content-type', 'content-disposition', 'content-security-policy', 'x-content-type-options'])
    if (r.headers.has(h)) headers.set(h, r.headers.get(h));
  // Signed out meanwhile: it isn't there any more.
  await (await keptIn(FILES))?.put(key, new Response(body, { headers }));
  for (const w of await self.clients.matchAll({ type: 'window' })) w.postMessage({ type: 'kept' });
}

const meeting = (url) => (typeof url === 'string' && url.startsWith('https://') ? url : null);

function sameOriginPath(url) {
  try {
    const u = new URL(url, self.location.origin);
    return u.origin === self.location.origin ? u.pathname + u.search : '/';
  } catch {
    return '/';
  }
}

/** Asks the pages one by one, a moment each, to play it: a page on its way out may never answer. */
async function heard(sound) {
  for (const page of (await self.clients.matchAll({ type: 'window' })).slice(0, 3)) {
    const yes = await new Promise((ok) => {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = (e) => ok(e.data === true);
      setTimeout(() => ok(false), 600);
      page.postMessage({ type: 'sound', sound }, [port2]);
    });
    if (yes) return true;
  }
  return false;
}

self.addEventListener('push', (event) => {
  let data = {};
  try {
    data = event.data ? event.data.json() : {};
  } catch {
    /* show a generic notification below */
  }
  const setBadge = async () => {
    if (typeof data.badge === 'number' && 'setAppBadge' in self.navigator) {
      await (data.badge > 0 ? self.navigator.setAppBadge(data.badge) : self.navigator.clearAppBadge()).catch(() => {});
    }
  };
  // The mail was read (or moved away) elsewhere: close its notifications (ClearPayload).
  if (data.type === 'clear') {
    const tags = new Set(Array.isArray(data.tags) ? data.tags : []);
    event.waitUntil(
      (async () => {
        for (const n of await self.registration.getNotifications()) if (tags.has(n.tag)) n.close();
        await setBadge();
      })(),
    );
    return;
  }
  const title =
    typeof data.title === 'string' && data.title
      ? data.title
      : { it: 'Nuova posta', de: 'Neue E-Mail' }[self.navigator.language.slice(0, 2)] || 'New mail';
  event.waitUntil(
    (async () => {
      // The sound chosen for the mailbox can only come from an open page: heard there, the notification itself keeps quiet.
      const silent = data.sound === 'none' || (typeof data.sound === 'string' && (await heard(data.sound)));
      // Browsers require a visible notification for every push, so always show one.
      await self.registration.showNotification(title, {
        body: typeof data.body === 'string' ? data.body : '',
        tag: typeof data.tag === 'string' ? data.tag : undefined,
        ...(silent && { silent }),
        icon: '/icons/icon-192.png',
        badge: '/icons/badge-96.png',
        data: { url: sameOriginPath(data.url || '/'), join: meeting(data.join) },
        // An online meeting starting: straight into it.
        ...(meeting(data.join) && {
          actions: [
            {
              action: 'join',
              title: { it: 'Partecipa', de: 'Teilnehmen' }[self.navigator.language.slice(0, 2)] || 'Join',
            },
          ],
        }),
      });
      await setBadge();
    })(),
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  if (event.action === 'join' && event.notification.data?.join)
    return event.waitUntil(self.clients.openWindow(event.notification.data.join));
  const url = (event.notification.data && event.notification.data.url) || '/';
  event.waitUntil(
    (async () => {
      const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      const existing = windows.find((w) => new URL(w.url).origin === self.location.origin);
      if (existing) {
        await existing.focus();
        // The app listens for this and navigates without a reload (see web/src/core/push.ts).
        existing.postMessage({ type: 'open', url });
        return;
      }
      await self.clients.openWindow(url);
    })(),
  );
});

// The push service rotated the subscription: register the new one with the server.
self.addEventListener('pushsubscriptionchange', (event) => {
  event.waitUntil(
    (async () => {
      const res = await fetch('/api/push', { credentials: 'same-origin' });
      if (!res.ok) return;
      const { publicKey } = await res.json();
      const sub =
        event.newSubscription ||
        (await self.registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: publicKey }));
      await fetch('/api/push/subscriptions', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'content-type': 'application/json', 'x-posta': '1' },
        body: JSON.stringify(sub.toJSON()),
      });
    })(),
  );
});
