/**
 * Navigation state <-> URL. Pure functions, no DOM access, so they can be unit tested.
 *
 *   /                                     unified inbox (all accounts' INBOX)
 *   /sent                                 sent mail of all accounts
 *   /spam                                 spam of all accounts
 *   /trash                                trash of all accounts
 *   /starred                              starred messages, whatever folder they are in (`in`: the open one's)
 *   /category/<id>                        messages of a category, whatever folder they are in
 *   /mail/<accountId>/<folder>            a folder of one account (folder is URI-encoded)
 *   /calendar[?day=2026-12-28]            the calendar, on a day
 *   ...?q=<text>                          server-side search in that view
 *   ...&unread=1                          only unread messages (IMAP UNSEEN, on the server)
 *   ...?open=<accountId>.<uidValidity>.<uid>
 *                                         an open message. Its folder is always the list's
 *                                         folder (INBOX in the unified view), so it isn't repeated.
 *
 * Overlays (compose, settings, accounts, the phone folder drawer) are not part of the URL: they
 * live in history.state on an entry with the same URL, so Back closes them and a reload doesn't
 * reopen a half-written message.
 */

export interface OpenMessage {
  accountId: string;
  uidValidity: string;
  uid: number;
  /** Only among starred messages and in categories, which come from any folder. */
  folder?: string;
}

export interface Route {
  /** null = unified inbox */
  accountId: string | null;
  folder: string;
  q: string;
  unread: boolean;
  open: OpenMessage | null;
  /** The calendar is shown in place of the mail. */
  calendar?: true;
  /** The day it opens on; without, today. */
  day?: string;
}

export type Overlay =
  'compose' | 'settings' | 'accounts' | 'outbox' | 'nav' | 'calendars' | 'subscriptions' | 'openings' | 'awaited';

export interface HistoryState {
  /** Set on entries the app pushed itself; Back from them stays inside the app. */
  app: true;
  overlay?: Overlay;
}

/** The folder meaning "every mailbox's sent mail", when none is chosen. The server understands it. */
export const SENT = '\\Sent';
/** The same for spam. */
export const SPAM = '\\Junk';
export const TRASH = '\\Trash';
export const DRAFTS = '\\Drafts';
/** Starred messages of every folder: here each message has its own. */
export const STARS = '\\Flagged';
/** The messages of a category: this and its id. Here too each message has its own folder. */
const CATEGORY = '\\Topic:';
export const categoryFolder = (id: string): string => CATEGORY + id;
export const categoryOf = (folder: string): string | undefined =>
  folder.startsWith(CATEGORY) ? folder.slice(CATEGORY.length) : undefined;
/** Lists of messages from any folder. */
const scattered = (folder: string): boolean => folder === STARS || categoryOf(folder) !== undefined;
export type UniqueUse = 'sent' | 'drafts' | 'junk' | 'trash' | 'flagged';
/** Folders of all mailboxes together: their address and what each mailbox's own is for. */
const UNIQUE: Record<string, { url: string; usage: UniqueUse }> = {
  [SENT]: { url: '/sent', usage: 'sent' },
  [DRAFTS]: { url: '/drafts', usage: 'drafts' },
  [SPAM]: { url: '/spam', usage: 'junk' },
  [TRASH]: { url: '/trash', usage: 'trash' },
  [STARS]: { url: '/starred', usage: 'flagged' },
};
export const uniqueUse = (folder: string): UniqueUse | undefined => UNIQUE[folder]?.usage;

export const HOME: Route = { accountId: null, folder: 'INBOX', q: '', unread: false, open: null };
export const CALENDAR: Route = { ...HOME, calendar: true };

const ID_RE = /^[A-Za-z0-9_-]{1,64}$/;

function parseOpen(raw: string | null): OpenMessage | null {
  if (!raw) return null;
  const m = /^([A-Za-z0-9_-]{1,64})\.(\d{1,20})\.(\d{1,10})$/.exec(raw);
  if (!m) return null;
  const uid = Number(m[3]);
  if (!Number.isSafeInteger(uid) || uid < 1) return null;
  return { accountId: m[1]!, uidValidity: m[2]!, uid };
}

export function parseLocation(pathname: string, search: string): Route {
  const params = new URLSearchParams(search);
  const q = (params.get('q') ?? '').slice(0, 500);
  const unread = params.get('unread') === '1';
  const open = parseOpen(params.get('open'));
  const parts = pathname.split('/').filter(Boolean);
  if (parts[0] === 'calendar' && parts.length === 1) {
    const day = params.get('day') ?? '';
    return /^20\d\d-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/.test(day) ? { ...CALENDAR, day } : { ...CALENDAR };
  }
  const uniqueFolder = parts.length === 1 && Object.keys(UNIQUE).find((f) => UNIQUE[f]!.url === `/${parts[0]}`);
  if (uniqueFolder) {
    const where = (params.get('in') ?? '').slice(0, 1000);
    return {
      accountId: null,
      folder: uniqueFolder,
      q,
      unread,
      open: uniqueFolder !== STARS ? open : open && where ? { ...open, folder: where } : null,
    };
  }
  if (parts[0] === 'category' && parts.length === 2 && ID_RE.test(parts[1]!)) {
    const where = (params.get('in') ?? '').slice(0, 1000);
    return {
      accountId: null,
      folder: categoryFolder(parts[1]!),
      q,
      unread,
      open: open && where ? { ...open, folder: where } : null,
    };
  }
  if (parts[0] === 'mail' && parts.length >= 3) {
    const accountId = parts[1]!;
    let folder: string;
    try {
      // Folder paths may contain '/', which is encoded; tolerate an unencoded one too.
      folder = parts.slice(2).map(decodeURIComponent).join('/');
    } catch {
      return { ...HOME };
    }
    if (!ID_RE.test(accountId) || !folder || folder.length > 1000) return { ...HOME };
    // An open message must belong to the account whose folder is shown.
    return { accountId, folder, q, unread, open: open && open.accountId === accountId ? open : null };
  }
  return { accountId: null, folder: 'INBOX', q, unread, open };
}

/** The address in security alerts, and those of the pages the apps ask for: opens the settings there. */
export const settingsSection = (search: string): 'sicurezza' | 'firme' | 'risposte' | null => {
  const s = new URLSearchParams(search).get('settings');
  return s === 'sicurezza' || s === 'firme' || s === 'risposte' ? s : null;
};

/** Nobody answered in time: opens the messages waiting for an answer. */
export const toAwaited = (search: string): boolean => new URLSearchParams(search).get('awaited') === '1';
/** The address in alerts about an assistant sending: opens the outbox. */
export const towardsOutbox = (search: string): boolean => new URLSearchParams(search).get('outbox') === '1';

export function buildUrl(route: Route): string {
  if (route.calendar) return route.day ? `/calendar?day=${route.day}` : '/calendar';
  const category = categoryOf(route.folder);
  const path = route.accountId
    ? `/mail/${encodeURIComponent(route.accountId)}/${encodeURIComponent(route.folder)}`
    : category
      ? `/category/${category}`
      : (UNIQUE[route.folder]?.url ?? '/');
  const params = new URLSearchParams();
  if (route.q) params.set('q', route.q);
  if (route.unread) params.set('unread', '1');
  if (route.open) params.set('open', `${route.open.accountId}.${route.open.uidValidity}.${route.open.uid}`);
  if (route.open?.folder && !route.accountId && scattered(route.folder)) params.set('in', route.open.folder);
  const qs = params.toString();
  return qs ? `${path}?${qs}` : path;
}

export function sameRoute(a: Route, b: Route): boolean {
  return buildUrl(a) === buildUrl(b);
}

/** The folder an open message lives in, given the route it was opened from. `ownFolderOf`: what an account calls its own sent, spam or trash folder; null until known. */
export function openMessageFolder(
  route: Route,
  ownFolderOf: (accountId: string, usage: UniqueUse) => string | undefined = () => undefined,
): string | null {
  if (route.accountId) return route.folder;
  if (scattered(route.folder)) return route.open?.folder ?? null;
  const usage = uniqueUse(route.folder);
  return usage ? ((route.open && ownFolderOf(route.open.accountId, usage)) ?? null) : 'INBOX';
}

/** The list a message view belongs to (used for "back" and for stale-message fallback). */
export function listRoute(route: Route): Route {
  return { ...route, open: null };
}

export function readHistoryState(state: unknown): HistoryState | null {
  if (!state || typeof state !== 'object' || (state as HistoryState).app !== true) return null;
  const overlay = (state as HistoryState).overlay;
  const valid: Overlay[] = [
    'compose',
    'settings',
    'accounts',
    'outbox',
    'nav',
    'calendars',
    'subscriptions',
    'openings',
    'awaited',
  ];
  return { app: true, ...(overlay && valid.includes(overlay) ? { overlay } : {}) };
}

/** Identity of a list view (what the list shows, ignoring which message is open). */
/** How the address names a message opened from `route`. */
export const toOpen = (
  route: Route,
  m: { accountId: string; folder: string; uidValidity: string; uid: number },
): OpenMessage => ({
  accountId: m.accountId,
  uidValidity: m.uidValidity,
  uid: m.uid,
  ...(route.accountId === null && scattered(route.folder) ? { folder: m.folder } : {}),
});

export function viewKey(route: Route): string {
  return buildUrl(listRoute(route));
}
