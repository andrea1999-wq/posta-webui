/**
 * Navigation state <-> URL. Pure functions, no DOM access, so they can be unit tested.
 *
 *   /                                     unified inbox (all accounts' INBOX)
 *   /sent                                 sent mail of all accounts
 *   /spam                                 spam of all accounts
 *   /mail/<accountId>/<folder>            a folder of one account (folder is URI-encoded)
 *   /calendar                             the calendar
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
}

export type Overlay = 'compose' | 'settings' | 'accounts' | 'outbox' | 'nav' | 'calendars' | 'subscriptions' | 'openings';

export interface HistoryState {
  /** Set on entries the app pushed itself; Back from them stays inside the app. */
  app: true;
  overlay?: Overlay;
}

/** The folder meaning "every mailbox's sent mail", when none is chosen. The server understands it. */
export const INVIATI = '\\Sent';
/** The same for spam. */
export const SPAM = '\\Junk';
/** Folders of all mailboxes together: their address and what each mailbox's own is for. */
const UNICHE: Record<string, { url: string; uso: 'sent' | 'junk' }> = { [INVIATI]: { url: '/sent', uso: 'sent' }, [SPAM]: { url: '/spam', uso: 'junk' } };
export const usoUnica = (folder: string): 'sent' | 'junk' | undefined => UNICHE[folder]?.uso;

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
  if (parts[0] === 'calendar' && parts.length === 1) return { ...CALENDAR };
  const unica = parts.length === 1 && Object.keys(UNICHE).find((f) => UNICHE[f]!.url === `/${parts[0]}`);
  if (unica) return { accountId: null, folder: unica, q, unread, open };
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

/** The address in security alerts: opens the settings on that page. */
export const versoSicurezza = (search: string): boolean => new URLSearchParams(search).get('settings') === 'sicurezza';

/** The address in alerts about an assistant sending: opens the outbox. */
export const versoUscita = (search: string): boolean => new URLSearchParams(search).get('outbox') === '1';

export function buildUrl(route: Route): string {
  if (route.calendar) return '/calendar';
  const path = route.accountId ? `/mail/${encodeURIComponent(route.accountId)}/${encodeURIComponent(route.folder)}` : (UNICHE[route.folder]?.url ?? '/');
  const params = new URLSearchParams();
  if (route.q) params.set('q', route.q);
  if (route.unread) params.set('unread', '1');
  if (route.open) params.set('open', `${route.open.accountId}.${route.open.uidValidity}.${route.open.uid}`);
  const qs = params.toString();
  return qs ? `${path}?${qs}` : path;
}

export function sameRoute(a: Route, b: Route): boolean {
  return buildUrl(a) === buildUrl(b);
}

/** The folder an open message lives in, given the route it was opened from. `sua`: what an account calls its own sent or spam folder; null until known. */
export function openMessageFolder(route: Route, sua: (accountId: string, uso: 'sent' | 'junk') => string | undefined = () => undefined): string | null {
  if (route.accountId) return route.folder;
  const uso = usoUnica(route.folder);
  return uso ? ((route.open && sua(route.open.accountId, uso)) ?? null) : 'INBOX';
}

/** The list a message view belongs to (used for "back" and for stale-message fallback). */
export function listRoute(route: Route): Route {
  return { ...route, open: null };
}

export function readHistoryState(state: unknown): HistoryState | null {
  if (!state || typeof state !== 'object' || (state as HistoryState).app !== true) return null;
  const overlay = (state as HistoryState).overlay;
  const valid: Overlay[] = ['compose', 'settings', 'accounts', 'outbox', 'nav', 'calendars', 'subscriptions', 'openings'];
  return { app: true, ...(overlay && valid.includes(overlay) ? { overlay } : {}) };
}

/** Identity of a list view (what the list shows, ignoring which message is open). */
export function viewKey(route: Route): string {
  return buildUrl(listRoute(route));
}
