// Posta service worker: phone/desktop notifications, and opening the page when the server can't be
// reached. The page's files are kept only by whoever keeps the mail on the device too, and it is the
// page that puts them there (web/src/offlineCollect.ts): without them everything goes to the server.
// The payload formats are built in server/src/hub.rs.

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

const SHELL = 'posta-app';
self.addEventListener('fetch', (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== self.location.origin || /^\/(api|auth|mcp)(\/|$)/.test(url.pathname)) return;
  if (request.mode === 'navigate') event.respondWith(page(request));
  else if (url.pathname.startsWith('/assets/')) event.respondWith(saved(url.pathname).then((r) => r || fetch(request)));
  else if (/^\/(icons\/|favicon|manifest)/.test(url.pathname)) event.respondWith(fetch(request).catch(async (e) => (await saved(url.pathname)) || Promise.reject(e)));
});
// `has` first: `open` would create it, and its being there means something.
const saved = async (path) => ((await caches.has(SHELL)) ? (await caches.open(SHELL)).match(path) : undefined);
/** The server's page if it comes soon enough, else the one kept. */
async function page(request) {
  const copy = await saved('/');
  const asked = fetch(request);
  if (!copy) return asked;
  const fine = asked.then((r) => (r.status >= 502 && r.status <= 504 ? copy : r), () => copy);
  return Promise.race([fine, new Promise((ok) => setTimeout(() => ok(copy), 5000))]);
}

function sameOriginPath(url) {
  try {
    const u = new URL(url, self.location.origin);
    return u.origin === self.location.origin ? u.pathname + u.search : '/';
  } catch {
    return '/';
  }
}

const meeting = (url) => (typeof url === 'string' && url.startsWith('https://') ? url : null);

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
  const title = typeof data.title === 'string' && data.title ? data.title : { it: 'Nuova posta', de: 'Neue E-Mail' }[self.navigator.language.slice(0, 2)] || 'New mail';
  event.waitUntil(
    (async () => {
      // Browsers require a visible notification for every push, so always show one.
      await self.registration.showNotification(title, {
        body: typeof data.body === 'string' ? data.body : '',
        tag: typeof data.tag === 'string' ? data.tag : undefined,
        icon: '/icons/icon-192.png',
        badge: '/icons/badge-96.png',
        data: { url: sameOriginPath(data.url || '/'), join: meeting(data.join) },
        // An online meeting starting: straight into it.
        ...(meeting(data.join) && { actions: [{ action: 'join', title: { it: 'Partecipa', de: 'Teilnehmen' }[self.navigator.language.slice(0, 2)] || 'Join' }] }),
      });
      await setBadge();
    })(),
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  if (event.action === 'join' && event.notification.data?.join) return event.waitUntil(self.clients.openWindow(event.notification.data.join));
  const url = (event.notification.data && event.notification.data.url) || '/';
  event.waitUntil(
    (async () => {
      const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      const existing = windows.find((w) => new URL(w.url).origin === self.location.origin);
      if (existing) {
        await existing.focus();
        // The app listens for this and navigates without a reload (see web/src/push.ts).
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
