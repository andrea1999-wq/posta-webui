import type {
  AttachedMessage,
  AttachmentView,
  InvoiceView,
  AccountFolders,
  ActionResult,
  AccountInput,
  AccountView,
  AssistantEvent,
  AssistantScope,
  AssistantRequest,
  AssistantView,
  Autosave,
  AutosaveInfo,
  CalendarSource,
  CalendarSourceInput,
  CalendarView,
  Invite,
  InviteAnswer,
  InviteResult,
  PlacesResponse,
  EventInput,
  EventProposal,
  EventsResponse,
  EventTarget,
  OauthProvider,
  Signature,
  Sound,
  SignatureInput,
  Awaited,
  Away,
  AwayStatus,
  Office,
  OfficeAway,
  OfficeClicks,
  OfficeMine,
  OfficePeople,
  OfficeSignature,
  OfficeSignatureInput,
  ReadyReplies,
  ReadyReply,
  ReadyReplyInput,
  SettingsImported,
  ServerOauth,
  ServerUsers,
  ServerVersion,
  UserLimits,
  OauthState,
  ReadAllResult,
  DiscoveredServers,
  Drives,
  DriveState,
  AuthMethods,
  Category,
  ComposePayload,
  DeviceSession,
  DomainName,
  DraftResult,
  ListResponse,
  Me,
  MessageAction,
  MessageCheck,
  StarRule,
  TopicsResponse,
  MessageDetail,
  MessageRef,
  OutboxItem,
  Passkey,
  SecurityEvent,
  Preferences,
  PushSubscriptionInput,
  SendResult,
  SubscriptionsResponse,
  TrackedMessage,
  Transfer,
  UndoInfo,
  WritingHelp,
  WritingHelpAsked,
  WritingHelpInput,
} from '../../../shared/types';
import { CURRENT_LANGUAGE, tr } from './language';
import { categoryOf, uniqueUse } from './routing';
import { ZONE } from '../calendar/calendar';
import { answer, arrived, isAway, whoAmI } from '../offline/connection';
import { acted, list } from '../offline/lists';
import { message } from '../offline/messages';

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly stale = false,
    /** Sign-in: the two-step verification code is missing. */
    readonly totpRequired = false,
    /** Not said by our server: it isn't there, or this device has no network. */
    readonly absent = false,
  ) {
    super(message);
  }
}

/** How long opening a message may take; the server gives up a little earlier (see mailbox.rs). */
export const MESSAGE_TIMEOUT_MS = 75_000;

/** Event fired when the server no longer recognises the session. */
export const EXPIRED = 'posta:scaduta';

async function request<T>(
  method: string,
  url: string,
  body?: unknown,
  opts: { timeoutMs?: number; keepalive?: boolean; signal?: AbortSignal } = {},
): Promise<T> {
  const headers: Record<string, string> = { 'x-posta': '1', 'x-lingua': CURRENT_LANGUAGE };
  let payload: BodyInit | undefined;
  if (body instanceof FormData) payload = body;
  else if (body instanceof Blob) {
    headers['content-type'] = 'application/octet-stream';
    payload = body;
  } else if (body !== undefined) {
    headers['content-type'] = 'application/json';
    payload = JSON.stringify(body);
  }
  const time = opts.timeoutMs ? AbortSignal.timeout(opts.timeoutMs) : undefined;
  // Older browsers can't join the two: being able to stop matters more.
  const signal = opts.signal && time && AbortSignal.any ? AbortSignal.any([opts.signal, time]) : (opts.signal ?? time);
  let res: Response;
  try {
    res = await fetch(url, {
      method,
      headers,
      body: payload,
      credentials: 'same-origin',
      signal,
      keepalive: opts.keepalive,
    });
  } catch (err) {
    // 408: not retried automatically; the user decides whether to try again.
    if (time?.aborted)
      throw new ApiError(tr`Ci sta mettendo troppo: il server di posta è lento o il messaggio è molto grande.`, 408);
    // Only what is kept can be read: doing things needs the server.
    if (isAway() && method !== 'GET')
      throw new ApiError(tr`Senza server si può solo leggere: riprova quando torna.`, 503, false, false, true);
    throw err;
  }
  if (!res.ok) {
    let msg = res.statusText;
    let stale = false;
    let totp = false;
    let absent = false;
    try {
      const j = (await res.json()) as { error?: string; stale?: boolean; totpRequired?: boolean };
      msg = j.error ?? msg;
      stale = !!j.stale;
      totp = !!j.totpRequired;
    } catch {
      // Not from our server: the proxy in front of it, while it restarts.
      absent = res.status >= 502 && res.status <= 504;
      if (absent) msg = tr`Il server non risponde. Riprova fra poco.`;
    }
    if (!absent) arrived();
    // Session expired or closed from another device: back to sign-in.
    if (res.status === 401 && url.startsWith('/api/') && url !== '/api/me') window.dispatchEvent(new Event(EXPIRED));
    throw new ApiError(msg, res.status, stale, totp, absent);
  }
  arrived();
  return (await res.json()) as T;
}

/** With a copy for when the server isn't there (offline/). `key`: the address without what doesn't change the answer. */
const kept = <T>(path: string, key = path) => answer<T>(key, () => request<T>('GET', path));

export const refQuery = (r: MessageRef) =>
  `accountId=${encodeURIComponent(r.accountId)}&folder=${encodeURIComponent(r.folder)}&uid=${r.uid}&uidValidity=${r.uidValidity}`;

export interface MailboxSel {
  /** null = unified inbox */
  accountId: string | null;
  folder: string;
}

/** pixel: like load, and this time tracking pixels pass too. */
export type RemoteMode = 'auto' | 'load' | 'pixel' | 'block';

/** Until when first pages of message lists ask the server to check with the mail server first (after Refresh). */
let freshUntil = 0;

/** An attachment: its number, or its part in large messages. */
type Piece = Pick<AttachmentView, 'index' | 'part'>;
const inviteRef = (r: MessageRef, a: Piece) => ({
  accountId: r.accountId,
  folder: r.folder,
  uid: r.uid,
  uidValidity: r.uidValidity,
  ...(a.part ? { part: a.part } : { index: a.index }),
  tz: ZONE,
});

export const api = {
  me: () => whoAmI(() => request<Me>('GET', '/api/me')),
  /** Only whether the server is back: what arrives counts, not what it says. */
  knock: () => request<Me>('GET', '/api/me', undefined, { timeoutMs: 20_000 }),
  savePreferences: (p: Preferences) => request<Preferences>('PUT', '/api/preferences', p),
  logout: () => request<{ redirect: string }>('POST', '/auth/logout'),
  authMethods: () => request<AuthMethods>('GET', '/auth/methods'),
  passwordLogin: (username: string, password: string, code = '') =>
    request<{ ok: true }>('POST', '/auth/password/login', { username, password, code }),
  register: (username: string, password: string, code = '') =>
    request<{ ok: true }>('POST', '/auth/password/register', { username, password, code }),
  changePassword: (current: string, next: string) => request<{ ok: true }>('PUT', '/api/password', { current, next }),
  twoFactor: () => request<{ enabled: boolean; recoveryCodes: number }>('GET', '/api/2fa'),
  twoFactorSetup: (password: string) =>
    request<{ secret: string; uri: string; qr: string }>('POST', '/api/2fa/setup', { password }),
  twoFactorEnable: (code: string) => request<{ recoveryCodes: string[] }>('POST', '/api/2fa/enable', { code }),
  twoFactorDisable: (password: string, code: string) =>
    request<{ ok: true }>('POST', '/api/2fa/disable', { password, code }),
  securityEvents: () => request<SecurityEvent[]>('GET', '/api/security-events'),
  passkeys: () => request<{ available: boolean; passkeys: Passkey[] }>('GET', '/api/passkeys'),
  passkeyStart: (password: string, code: string) =>
    request<{ challenge: string; rpId: string; userId: string; userName: string; exclude: string[] }>(
      'POST',
      '/api/passkeys/start',
      { password, code },
    ),
  addPasskey: (p: {
    name: string;
    id: string;
    clientData: string;
    authenticatorData: string;
    publicKey: string;
    alg: number;
  }) => request<unknown>('POST', '/api/passkeys', p),
  deletePasskey: (id: string) => request<unknown>('DELETE', `/api/passkeys/${encodeURIComponent(id)}`),
  appCode: (challenge: string) => request<{ code: string }>('POST', '/auth/app/code', { challenge }),
  passkeyLoginStart: () => request<{ challenge: string; rpId: string }>('POST', '/auth/passkey/start'),
  passkeyLogin: (p: {
    id: string;
    clientData: string;
    authenticatorData: string;
    signature: string;
    userHandle: string | null;
  }) => request<{ ok: true }>('POST', '/auth/passkey/login', p),
  sessions: () => request<DeviceSession[]>('GET', '/api/sessions'),
  closeSession: (id: string) => request<{ ok: true }>('DELETE', `/api/sessions/${encodeURIComponent(id)}`),
  closeOtherSessions: () => request<{ closed: number }>('POST', '/api/sessions/revoke-others'),

  notSpam: (messages: MessageRef[]) => request<{ ok: true }>('POST', '/api/not-spam', { messages }),
  spamLearned: () => request<{ spam: number; ham: number }>('GET', '/api/spam'),
  spamForget: () => request<{ spam: number; ham: number }>('DELETE', '/api/spam'),
  spamLearn: () =>
    request<{ spam: number; ham: number; errors: { accountId: string; error: string }[] }>('POST', '/api/spam/learn'),

  accounts: () => kept<AccountView[]>('/api/accounts'),
  testAccount: (account: AccountInput, id?: string) =>
    request<{ ok: true }>('POST', '/api/accounts/test', { account, id }),
  discoverAccount: (email: string) =>
    request<{ found: DiscoveredServers | null }>('POST', '/api/accounts/discover', { email }),
  createAccount: (a: AccountInput) => request<AccountView>('POST', '/api/accounts', a),
  /** Empty: the one of the device again. */
  accountSound: (id: string, sound: Sound | '') =>
    request<Preferences>('PUT', `/api/accounts/${encodeURIComponent(id)}/sound`, { sound }),
  updateAccount: (id: string, a: AccountInput) =>
    request<AccountView>('PUT', `/api/accounts/${encodeURIComponent(id)}`, a),
  deleteAccount: (id: string) => request<{ ok: true }>('DELETE', `/api/accounts/${encodeURIComponent(id)}`),

  users: () => request<ServerUsers>('GET', '/api/users'),
  inviteUser: (note: string) => request<{ url: string; expiresAt: string }>('POST', '/api/users/invites', { note }),
  deleteInvite: (id: string) => request<ServerUsers>('DELETE', `/api/users/invites/${encodeURIComponent(id)}`),
  setLimits: (l: UserLimits) => request<ServerUsers>('PUT', '/api/users/limits', l),
  setUserLimits: (id: string, l: UserLimits) =>
    request<ServerUsers>('PUT', `/api/users/${encodeURIComponent(id)}/limits`, l),
  resetUser: (id: string, password: string) =>
    request<{ url: string; expiresAt: string }>('POST', `/api/users/${encodeURIComponent(id)}/reset`, { password }),
  deleteUser: (id: string, password: string) =>
    request<ServerUsers>('POST', `/api/users/${encodeURIComponent(id)}/delete`, { password }),
  setManager: (id: string, manager: boolean, password: string) =>
    request<ServerUsers>('POST', `/api/users/${encodeURIComponent(id)}/role`, { manager, password }),
  giveServer: (id: string, password: string) =>
    request<ServerUsers>('POST', `/api/users/${encodeURIComponent(id)}/owner`, { password }),
  invitation: (code: string) =>
    request<{ username: string | null; expiresAt: string }>('POST', '/auth/invite', { code }),
  acceptInvitation: (code: string, username: string, password: string) =>
    request<{ ok: true }>('POST', '/auth/invite/accept', { code, username, password }),
  serverVersion: () => request<ServerVersion>('GET', '/api/server/version'),
  setServerVersionCheck: (check: boolean) => request<ServerVersion>('PUT', '/api/server/version', { check }),
  checkServerVersion: () => request<ServerVersion>('POST', '/api/server/version/check'),
  serverOauth: () => request<ServerOauth[]>('GET', '/api/server/oauth'),
  setServerOauth: (who: OauthProvider, a: { clientId: string; secret: string }) =>
    request<ServerOauth[]>('PUT', `/api/server/oauth/${who}`, a),
  clearServerOauth: (who: OauthProvider) => request<ServerOauth[]>('DELETE', `/api/server/oauth/${who}`),
  startOauth: (
    who: OauthProvider,
    a: { email: string; displayName: string; color: string; calendar?: boolean; files?: boolean },
  ) => request<{ id: string; url: string }>('POST', `/api/oauth/${who}/start`, a),
  oauthState: (who: OauthProvider, id: string) =>
    request<OauthState>('GET', `/api/oauth/${who}/start/${encodeURIComponent(id)}`),

  calendars: () => kept<CalendarSource[]>('/api/calendars'),
  updateCalendar: (c: CalendarView) =>
    request<CalendarSource[]>('PUT', `/api/calendars/${encodeURIComponent(c.id)}`, {
      name: c.name,
      color: c.color,
      visible: c.visible,
    }),
  addCalendarSource: (s: CalendarSourceInput) => request<CalendarSource[]>('POST', '/api/calendar-sources', s),
  deleteCalendarSource: (id: string) =>
    request<CalendarSource[]>('DELETE', `/api/calendar-sources/${encodeURIComponent(id)}`),
  refreshCalendarSource: (id: string) =>
    request<CalendarSource[]>('POST', `/api/calendar-sources/${encodeURIComponent(id)}/refresh`),
  events: (from: string, to: string, tz: string, fast = false) => {
    const path = `/api/events?${new URLSearchParams({ from, to, tz })}`;
    return kept<EventsResponse>(fast ? `${path}&fast=1` : path, path);
  },
  searchEvents: (q: string) =>
    request<EventsResponse>('GET', `/api/events/search?${new URLSearchParams({ q, tz: ZONE })}`, undefined, {
      timeoutMs: MESSAGE_TIMEOUT_MS,
    }),
  places: (q: string) => request<PlacesResponse>('GET', `/api/places?${new URLSearchParams({ q })}`),
  /** The event a message talks about, to fill in the form. */
  messageEvent: (r: MessageRef) =>
    request<EventProposal>('GET', `/api/message/event?${refQuery(r)}&tz=${encodeURIComponent(ZONE)}`, undefined, {
      timeoutMs: MESSAGE_TIMEOUT_MS,
    }),
  /** The appointments of an attached .ics; `saved`: also whether they are in a calendar already. */
  invite: (r: MessageRef, a: Piece, saved: boolean) =>
    request<Invite>(
      'GET',
      `/api/invite?${refQuery(r)}&${a.part ? `part=${encodeURIComponent(a.part)}` : `index=${a.index}`}&tz=${encodeURIComponent(ZONE)}${saved ? '&saved=1' : ''}`,
      undefined,
      { timeoutMs: MESSAGE_TIMEOUT_MS },
    ),
  acceptInvite: (r: MessageRef, a: Piece, calendarId: string) =>
    request<InviteResult>(
      'POST',
      '/api/invite',
      { calendarId, message: inviteRef(r, a) },
      { timeoutMs: MESSAGE_TIMEOUT_MS },
    ),
  /** `calendarId`: where to keep it; `null`: only the answer leaves. */
  answerInvite: (r: MessageRef, a: Piece, answer: InviteAnswer, calendarId: string | null) =>
    request<InviteResult>(
      'POST',
      '/api/invite/answer',
      { answer, calendarId, message: inviteRef(r, a) },
      { timeoutMs: MESSAGE_TIMEOUT_MS },
    ),
  /** The appointments of an .ics opened from the device: `content` is its text. */
  fileEvents: (content: string, saved: boolean) =>
    request<Invite>('POST', '/api/invite/file', { content, saved, tz: ZONE }, { timeoutMs: MESSAGE_TIMEOUT_MS }),
  keepFileEvents: (content: string, calendarId: string) =>
    request<InviteResult>(
      'POST',
      '/api/invite/file/keep',
      { content, calendarId, tz: ZONE },
      { timeoutMs: MESSAGE_TIMEOUT_MS },
    ),
  createEvent: (calendarId: string, event: EventInput) =>
    request<{ uid: string }>('POST', '/api/events', { calendarId, event }),
  updateEvent: (target: EventTarget, event: EventInput) => request<unknown>('PUT', '/api/events', { target, event }),
  /** `single`: only that occurrence, the others stay. */
  deleteEvent: (target: EventTarget, single: boolean, tz: string) =>
    request<unknown>('POST', '/api/events/delete', { target, single, tz }),

  signatures: () => request<Signature[]>('GET', '/api/signatures'),
  addSignature: ({ name, html, accountId, template, design }: SignatureInput) =>
    request<Signature>('POST', '/api/signatures', { name, html, accountId, template, design }),
  changeSignature: ({ id, name, html, accountId, template, design }: Signature) =>
    request<Signature>('PUT', `/api/signatures/${id}`, { name, html, accountId, template, design }),
  removeSignature: (id: string) => request<{ ok: boolean }>('DELETE', `/api/signatures/${id}`),

  office: () => request<Office>('GET', '/api/office'),
  officeMine: (accountId: string) =>
    request<OfficeMine>('GET', `/api/office/mine?accountId=${encodeURIComponent(accountId)}`),
  addOfficeSignature: (s: OfficeSignatureInput) => request<OfficeSignature>('POST', '/api/office/signatures', s),
  changeOfficeSignature: ({ id, ...s }: OfficeSignature) =>
    request<OfficeSignature>('PUT', `/api/office/signatures/${id}`, s),
  removeOfficeSignature: (id: string) => request<{ ok: boolean }>('DELETE', `/api/office/signatures/${id}`),
  orderOfficeSignatures: (ids: string[]) => request<{ ok: boolean }>('PUT', '/api/office/order', { ids }),
  saveOfficePeople: (people: OfficePeople) => request<OfficePeople>('PUT', '/api/office/people', { people }),
  previewOffice: (html: string, email: string) =>
    request<{ html: string }>('POST', '/api/office/preview', { html, email }),
  officeClicks: () => request<OfficeClicks>('GET', '/api/office/clicks'),

  replies: () => request<ReadyReplies>('GET', '/api/replies'),
  sharedReplies: () => request<{ replies: ReadyReply[] }>('GET', '/api/office/replies'),
  /** Without an id, a new one. `shared`: for everybody, by whoever manages the server. */
  saveReply: (r: ReadyReply | ReadyReplyInput, shared: boolean) => {
    const [url, body] = [
      shared ? '/api/office/replies' : '/api/replies',
      { name: r.name, html: r.html, senders: r.senders ?? [] },
    ];
    return 'id' in r ? request<ReadyReply>('PUT', `${url}/${r.id}`, body) : request<ReadyReply>('POST', url, body);
  },
  removeReply: (id: string, shared: boolean) =>
    request<{ ok: boolean }>('DELETE', `${shared ? '/api/office/replies' : '/api/replies'}/${id}`),
  replyText: (id: string, m: { accountId: string; to: string; subject: string }) =>
    request<{ html: string; text: string }>('POST', `/api/replies/${id}/text`, m),

  away: () => request<AwayStatus>('GET', '/api/away'),
  saveAway: (a: Away) => request<AwayStatus>('PUT', '/api/away', a),
  officeAway: () => request<{ away: OfficeAway[] }>('GET', '/api/office/away'),
  saveOfficeAway: (away: OfficeAway[]) => request<{ away: OfficeAway[] }>('PUT', '/api/office/away', { away }),

  awaited: () => request<{ messages: Awaited[] }>('GET', '/api/awaited'),
  awaitUntil: (id: string, until: string) => request<{ messages: Awaited[] }>('PUT', `/api/awaited/${id}`, { until }),
  stopAwaiting: (id: string) => request<{ messages: Awaited[] }>('DELETE', `/api/awaited/${id}`),
  /** The page of that very message in Sent. */
  awaitedPage: (id: string) => request<{ url: string }>('GET', `/api/awaited/${id}/open`),
  importSettings: (file: string) => {
    let settings: unknown;
    try {
      settings = JSON.parse(file);
    } catch {
      throw new Error(tr`Questo file non contiene le impostazioni di Posta`);
    }
    return request<SettingsImported>('POST', '/api/settings/import', settings);
  },

  askWritingHelp: (h: WritingHelpInput) => request<WritingHelpAsked>('POST', '/api/writing-help', h),
  writingHelp: (id: string) => request<WritingHelp>('GET', `/api/writing-help/${id}`),
  dropWritingHelp: (id: string) =>
    request<{ ok: boolean }>('DELETE', `/api/writing-help/${id}`, undefined, { keepalive: true }),

  transfers: () => request<Transfer[]>('GET', '/api/transfers'),
  transferRemove: (id: string) => request<{ ok: boolean }>('DELETE', `/api/transfers/${id}`),
  exportLock: (id: string, password: string) => request<{ ok: boolean }>('POST', '/api/export', { id, password }),
  importStart: (name: string, size: number) =>
    request<{ id: string; chunk: number }>('POST', '/api/import', { name, size }),
  /** `password`: of the file, if it is protected (otherwise the server answers 423). */
  importRun: (id: string, accountId: string, folder: string | null, password?: string) =>
    request<Transfer>('POST', `/api/import/${id}`, { accountId, folder, password }),
  importDiscard: (id: string) => request<{ ok: boolean }>('DELETE', `/api/import/${id}`),

  assistants: () => request<{ url: string; tokens: AssistantView[] }>('GET', '/api/assistants'),
  createAssistant: (a: {
    name: string;
    scopes: AssistantScope[];
    accounts: string[] | null;
    days: number | null;
    password: string;
  }) => request<{ token: string }>('POST', '/api/assistants', a),
  /** `search`: what the assistant wrote in the address it sent the user to. */
  assistantRequest: (search: string) => request<AssistantRequest>('GET', `/api/assistants/request?${search}`),
  grantAssistant: (a: {
    request: Record<string, string>;
    scopes: AssistantScope[];
    accounts: string[] | null;
    days: number | null;
    password: string;
  }) => request<{ redirect: string }>('POST', '/api/assistants/grant', a),
  assistantActivity: () => request<AssistantEvent[]>('GET', '/api/assistants/activity'),
  deleteAssistant: (id: string) => request<{ ok: true }>('DELETE', `/api/assistants/${encodeURIComponent(id)}`),

  folders: () => kept<AccountFolders[]>('/api/folders'),

  /** The user asked to refresh: the next message lists must not come from a cache that may be behind. */
  requestFresh: () => {
    freshUntil = Date.now() + 5000;
  },

  /** quick: whatever the server already has of the first page or of the search, at once (`stale`), if anything. */
  messages: (sel: MailboxSel, cursor: string | null, q: string, unread: boolean, quick = false, fast = false) => {
    const p = new URLSearchParams();
    if (sel.accountId) {
      p.set('accountId', sel.accountId);
      p.set('folder', sel.folder);
    } else if (uniqueUse(sel.folder) || categoryOf(sel.folder)) p.set('folder', sel.folder);
    if (cursor) p.set('cursor', cursor);
    if (q) p.set('q', q);
    if (unread) p.set('unread', '1');
    if (quick) p.set('quick', '1');
    if (fast) p.set('fast', '1');
    if (!cursor && Date.now() < freshUntil) p.set('fresh', '1');
    return list(sel, cursor, q, unread, () => request<ListResponse>('GET', `/api/messages?${p.toString()}`));
  },
  /** Pages and messages to keep on the device: the server doesn't take them as opened. */
  messagesToKeep: (folder: string, cursor: string | null) =>
    request<ListResponse>(
      'GET',
      `/api/messages?${new URLSearchParams({ limit: '100', ...(folder === 'INBOX' ? {} : { folder }), ...(cursor ? { cursor } : {}) })}`,
      undefined,
      { timeoutMs: 60_000 },
    ),
  messageToKeep: (r: MessageRef) =>
    request<MessageDetail>('GET', `/api/offline/message?${refQuery(r)}`, undefined, { timeoutMs: MESSAGE_TIMEOUT_MS }),
  /** auto: the server applies the sender-domain allowlist; load / block: override it. */
  message: (r: MessageRef, remote: RemoteMode) =>
    message(r, remote === 'auto', () =>
      request<MessageDetail>(
        'GET',
        `/api/message?${refQuery(r)}${remote === 'auto' ? '' : `&remote=${remote === 'block' ? 0 : 1}${remote === 'pixel' ? '&pixel=1' : ''}`}`,
        undefined,
        {
          timeoutMs: MESSAGE_TIMEOUT_MS,
        },
      ),
    ),
  /** Antivirus and signs of fraud, on our server. */
  unsubscribe: (r: MessageRef, forged = false) =>
    request<{ ok: true; host: string }>(
      'POST',
      '/api/message/unsubscribe',
      { accountId: r.accountId, folder: r.folder, uid: r.uid, uidValidity: r.uidValidity, forged },
      { timeoutMs: 30_000 },
    ),
  /** `once`: the server doesn't check again what it has already checked. */
  checkMessage: (r: MessageRef) =>
    request<MessageCheck>(
      'POST',
      '/api/message/check',
      { accountId: r.accountId, folder: r.folder, uid: r.uid, uidValidity: r.uidValidity, once: true },
      { timeoutMs: 95_000 },
    ),
  /** The warnings of the check are wrong, or they weren't after all: the server learns it, and answers with the new outcome. */
  wrongCheck: (r: MessageRef, wrong: boolean) =>
    request<MessageCheck>(
      'POST',
      '/api/message/check/wrong',
      { accountId: r.accountId, folder: r.folder, uid: r.uid, uidValidity: r.uidValidity, wrong },
      { timeoutMs: 95_000 },
    ),
  /** By part for messages that were opened without downloading them whole, else by index. */
  /** `inside`: the way down to an attachment of an attached message, e.g. [0, 2]. */
  attachmentUrl: (r: MessageRef, a: Pick<AttachmentView, 'index' | 'part'>, inside: number[] = []) =>
    `/api/attachment?${refQuery(r)}&${a.part ? `part=${encodeURIComponent(a.part)}` : `index=${a.index}`}${inside.length ? `&inside=${inside.join('.')}` : ''}`,
  /** An attached message, to read here: `url` is the one to download it. */
  attachedMessage: (url: string, images: boolean) =>
    request<AttachedMessage>(
      'GET',
      url.replace('/api/attachment?', '/api/attachment/message?') + (images ? '&remote=1' : ''),
      undefined,
      { timeoutMs: MESSAGE_TIMEOUT_MS },
    ),
  /** An electronic invoice among the attachments: `url` is the one to download it. */
  invoice: (url: string) =>
    request<{ invoices: InvoiceView[]; warning: string }>(
      'GET',
      url.replace('/api/attachment?', '/api/attachment/invoice?'),
      undefined,
      { timeoutMs: MESSAGE_TIMEOUT_MS },
    ),
  /** All of them in a .zip, in a folder named after the message. */
  attachmentsZipUrl: (r: MessageRef, l: Pick<AttachmentView, 'index' | 'part'>[], folder: string) =>
    `/api/attachments/zip?${refQuery(r)}&all=${encodeURIComponent(l.map((a) => (a.part ? `p${a.part}` : a.index)).join(','))}&name=${encodeURIComponent(folder.slice(0, 200))}`,
  /** Messages sent with the reading pixel. */
  forgetTracked: (m: Pick<TrackedMessage, 'accountId' | 'messageId'>) =>
    request('POST', '/api/tracked/forget', { accountId: m.accountId, messageId: m.messageId }),
  /** The page of that very message in Sent. */
  trackedPage: (m: Pick<TrackedMessage, 'accountId' | 'messageId'>) =>
    request<{ url: string }>(
      'GET',
      `/api/tracked/open?${new URLSearchParams({ accountId: m.accountId, messageId: m.messageId })}`,
    ),
  tracked: () => request<{ messages: TrackedMessage[] }>('GET', '/api/tracked'),
  subscriptions: () => request<SubscriptionsResponse>('GET', '/api/subscriptions'),
  /** A bit at a time: called again until `remaining` is zero. */
  trashSubscription: (accountId: string, address: string) =>
    request<{ undo: UndoInfo[]; moved: number; remaining: number }>(
      'POST',
      '/api/subscriptions/trash',
      { accountId, address },
      { timeoutMs: 120_000 },
    ),
  readAll: (sel: MailboxSel) => request<ReadAllResult>('POST', '/api/folders/read', sel),
  action: async (messages: MessageRef[], action: MessageAction) => {
    const r = await request<ActionResult>('POST', '/api/messages/actions', { messages, action });
    void acted(messages, action);
    return r;
  },

  send: (payload: ComposePayload, files: File[]) =>
    request<SendResult>('POST', '/api/send', composeForm(payload, files)),
  saveDraft: (payload: ComposePayload, files: File[]) =>
    request<DraftResult>('POST', '/api/drafts', composeForm(payload, files)),
  outbox: () => request<OutboxItem[]>('GET', '/api/outbox'),
  /** Stops the send: the message goes back to Drafts. */
  cancelSend: (id: string) => request<DraftResult>('POST', `/api/outbox/${encodeURIComponent(id)}/cancel`),
  autosaves: () => request<AutosaveInfo[]>('GET', '/api/autosaves'),
  autosave: (id: string) => request<Autosave>('GET', `/api/autosaves/${encodeURIComponent(id)}`),
  /** Even while the page is closing, if the message is short enough for browsers (64 KB). */
  putAutosave: (id: string, a: Autosave) =>
    request<{ updatedAt: string }>('PUT', `/api/autosaves/${encodeURIComponent(id)}`, a, {
      timeoutMs: 30_000,
      keepalive: a.html.length < 15_000,
    }),
  deleteAutosave: (id: string) => request<{ ok: true }>('DELETE', `/api/autosaves/${encodeURIComponent(id)}`),
  sendNow: (id: string) => request<{ ok: true }>('POST', `/api/outbox/${encodeURIComponent(id)}/send-now`),
  discardSend: (id: string) => request<{ ok: true }>('DELETE', `/api/outbox/${encodeURIComponent(id)}`),
  /** Corrects a sender's group in smart mail; null = automatic again. `message`: where it was said, to learn from it too. */
  setCategory: (address: string, category: Category | null, message?: MessageRef) =>
    request<{ ok: true }>('POST', '/api/categories', {
      address,
      category,
      message: message && {
        accountId: message.accountId,
        folder: message.folder,
        uid: message.uid,
        uidValidity: message.uidValidity,
      },
    }),

  starRules: () => request<StarRule[]>('GET', '/api/star-rules'),
  addStarRule: (r: Omit<StarRule, 'id'> & { existing: boolean }) =>
    request<{ rules: StarRule[]; starred: number; unreachable: string[] }>('POST', '/api/star-rules', r, {
      timeoutMs: 95_000,
    }),
  removeStarRule: (id: string) => request<StarRule[]>('DELETE', `/api/star-rules/${encodeURIComponent(id)}`),
  topics: () => kept<TopicsResponse>('/api/topics'),
  addTopic: (name: string, rules: Omit<StarRule, 'id'>[]) =>
    request<TopicsResponse>('POST', '/api/topics', { name, rules }, { timeoutMs: 95_000 }),
  changeTopic: (id: string, name: string, rules: Omit<StarRule, 'id'>[]) =>
    request<TopicsResponse>('PUT', `/api/topics/${encodeURIComponent(id)}`, { name, rules }, { timeoutMs: 95_000 }),
  deleteTopic: (id: string) => request<TopicsResponse>('DELETE', `/api/topics/${encodeURIComponent(id)}`),
  topicInMenu: (id: string, on: boolean) =>
    request<TopicsResponse>('PUT', `/api/topics/${encodeURIComponent(id)}/menu`, { on }),
  topicsOn: (on: boolean) => request<TopicsResponse>('PUT', '/api/topics/settings', { on }),
  topicDefaults: () => request<TopicsResponse>('POST', '/api/topics/defaults'),
  /** The user puts messages in a category (null: none); `sender`: the sender's other ones too. */
  setTopic: (messages: MessageRef[], topic: string | null, sender: boolean) =>
    request<TopicsResponse>('POST', '/api/topics/said', { messages, topic, sender }),
  starredUnread: () => kept<{ unread: number }>('/api/starred/unread'),
  pixelAllowed: () => request<string[]>('GET', '/api/pixel-allowed'),
  allowPixel: (who: string) => request<string[]>('POST', '/api/pixel-allowed', { who }),
  blockPixel: (who: string) => request<string[]>('DELETE', `/api/pixel-allowed/${encodeURIComponent(who)}`),
  imageDomains: () => request<DomainName[]>('GET', '/api/image-domains'),
  addImageDomain: (domain: string) => request<DomainName[]>('POST', '/api/image-domains', { domain }),
  removeImageDomain: (domain: string) =>
    request<DomainName[]>('DELETE', `/api/image-domains/${encodeURIComponent(domain)}`),

  pushKey: () => request<{ publicKey: string }>('GET', '/api/push'),
  addPushSubscription: (sub: PushSubscriptionInput) => request<{ ok: true }>('POST', '/api/push/subscriptions', sub),
  removePushSubscription: (endpoint: string) =>
    request<{ ok: true }>('DELETE', '/api/push/subscriptions', { endpoint }),
  testPush: () => request<{ delivered: number }>('POST', '/api/push/test'),

  drives: () => request<Drives>('GET', '/api/drives'),
  checkDrives: () => request<{ google: DriveState }>('GET', '/api/drives/check'),
  removeDrive: (id: string) => request<Drives>('DELETE', `/api/drives/${encodeURIComponent(id)}`),
  /** Files too big for a message, in pieces of `chunk` bytes to the user's Drive or OneDrive. */
  startUpload: (f: { driveId: string; name: string; type: string; size: number }) =>
    request<{ id: string; chunk: number }>('POST', '/api/uploads', f),
  /** `next`: where to go on from; `url`: it's all there, and this is its link. */
  uploadChunk: (id: string, from: number, piece: Blob, signal: AbortSignal) =>
    request<{ next: number; url?: string }>('PUT', `/api/uploads/${encodeURIComponent(id)}?from=${from}`, piece, {
      timeoutMs: 10 * 60_000,
      signal,
    }),
  /** Stops it, or deletes the file just uploaded. */
  cancelUpload: (id: string) => request<{ ok: true }>('DELETE', `/api/uploads/${encodeURIComponent(id)}`),
  /** Bytes of attachments that fit in a message from this mailbox. */
  sendLimit: (accountId: string) =>
    request<{ files: number }>('GET', `/api/send-limit?accountId=${encodeURIComponent(accountId)}`),
  /** Latest searches, newest first, the same on every device. */
  searches: () => request<string[]>('GET', '/api/searches'),
  rememberSearch: (q: string) => request<string[]>('POST', '/api/searches', { q }),
  /** Without one, all of them. */
  forgetSearch: (q?: string) => request<string[]>('POST', '/api/searches/remove', { q }),
  recipients: (q: string) =>
    request<{ name: string; address: string }[]>('GET', `/api/recipients?q=${encodeURIComponent(q)}`),
};

function composeForm(payload: ComposePayload, files: File[]): FormData {
  const form = new FormData();
  form.append('payload', JSON.stringify(payload));
  for (const f of files) form.append('files', f, f.name);
  return form;
}
