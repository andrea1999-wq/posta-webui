import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { ClientEvent, MessageAction, MessageDetail, MessageRef, MessageSummary, Preferences, ServerEvent } from '../../shared/types';
import { api, SCADUTA, type MailboxSel } from './api';
import { collect } from './offlineCollect';
import { actionsPending, fetchMessageList, runMessageAction, updateMessageLists, type ActionOutcome } from './messageActions';
import { FUSO } from './calendar';
import { lateMessages, useAway, useOffline } from './offline';
import { closeNotifications } from './push';
import { TEMI } from './themes';
import { categoriaDi, usoUnica } from './routing';
import { applyThemeColor } from './themeColor';
import { refKey } from './util';

export const useMe = () => useQuery({ queryKey: ['me'], queryFn: api.me, retry: false, staleTime: Infinity });
export const useAccounts = (enabled: boolean) => useQuery({ queryKey: ['accounts'], queryFn: api.accounts, enabled, staleTime: 60_000 });
export const useFolders = (enabled: boolean) =>
  useQuery({ queryKey: ['folders'], queryFn: api.folders, enabled, staleTime: 30_000, refetchInterval: 120_000 });

/** Starred messages still unread. Under `folders`, so whatever refreshes the counts refreshes this one too. */
export const useStarredUnread = (enabled: boolean) =>
  useQuery({ queryKey: ['folders', 'starred'], queryFn: api.starredUnread, enabled, staleTime: 30_000, refetchInterval: 120_000 }).data?.unread ?? 0;

/** Categories and how many messages each has; asked again sooner while the server is still reading. */
export const useTopics = (enabled: boolean) =>
  useQuery({ queryKey: ['folders', 'topics'], queryFn: api.topics, enabled, staleTime: 30_000, refetchInterval: (q) => (q.state.data?.preparing ? 5_000 : 120_000) }).data;

export const useCalendars = (enabled: boolean) => useQuery({ queryKey: ['calendars'], queryFn: api.calendars, enabled, staleTime: 5 * 60_000 });
export const useEvents = (from: string, to: string, enabled: boolean) =>
  useQuery({ queryKey: ['events', from, to], queryFn: () => api.events(from, to, FUSO), enabled, staleTime: 60_000, refetchInterval: 5 * 60_000, placeholderData: keepPreviousData });

/** Outbox: sends scheduled, cancellable or failed. */
export const useOutbox = (enabled: boolean) => useQuery({ queryKey: ['outbox'], queryFn: api.outbox, enabled, staleTime: 30_000, refetchInterval: 60_000 });

export function useMessages(sel: MailboxSel, q: string, unread: boolean, enabled: boolean) {
  const qc = useQueryClient();
  const queryKey = ['messages', sel.accountId, sel.accountId || usoUnica(sel.folder) || categoriaDi(sel.folder) ? sel.folder : '', q, unread];
  const list = useInfiniteQuery({
    queryKey,
    // Nothing on screen yet: take what the server remembers, the real list follows right after.
    queryFn: ({ pageParam }) => {
      const state = qc.getQueryState(queryKey);
      const first = state?.data === undefined;
      // Slow mailboxes may come later only in pages being added: when reloading, their messages
      // would disappear from the screen for a moment.
      const adding = first || !!(state.fetchMeta as { fetchMore?: unknown } | null)?.fetchMore;
      return fetchMessageList(qc, () => api.messages(sel, pageParam, q, unread, pageParam === null && !q && first, adding));
    },
    initialPageParam: null as string | null,
    getNextPageParam: (last) => last.cursor,
    enabled,
    staleTime: 20_000,
    // INBOX changes arrive via IDLE; this also catches changes in other folders.
    refetchInterval: 120_000,
  });
  const stale = !!list.data?.pages[0]?.stale;
  const { refetch } = list;
  const key = queryKey.join('\0');
  useEffect(() => {
    if (stale && !actionsPending(qc)) void refetch();
  }, [stale, key, refetch, qc]);
  // Some mailboxes were too slow for the last page: the next one brings them.
  const pending = !!list.data?.pages.at(-1)?.pending?.length;
  const { isFetching, isError, fetchNextPage } = list;
  useEffect(() => {
    if (pending && !isFetching && !isError) void fetchNextPage();
  }, [pending, isFetching, isError, fetchNextPage]);
  return list;
}

/** Apply a transformation to every cached message list (optimistic updates). */
export function useMessageCache() {
  const qc = useQueryClient();
  return useCallback((fn: (m: MessageSummary) => MessageSummary | null) => updateMessageLists(qc, fn), [qc]);
}

/**
 * Run a message action with an optimistic cache update and a refetch afterwards. Resolves with a
 * plan to undo it (null if it failed or can't be undone). See messageActions.ts.
 */
export function useMessageAction(onError: (msg: string) => void) {
  const qc = useQueryClient();
  return useCallback(
    (refs: MessageRef[], action: MessageAction): Promise<ActionOutcome> => {
      void closeNotifications(refs, action);
      return runMessageAction(qc, refs, action, { send: api.action, onError });
    },
    [qc, onError],
  );
}

/** In front of the user right now: phone notifications are held back while this is true. */
const isActive = () => document.visibilityState === 'visible' && document.hasFocus();

export type SnoozeEndedEvent = Extract<ServerEvent, { type: 'snoozeEnded' }>;
export type OutboxEvent = Extract<ServerEvent, { type: 'outbox' }>;
export type ReminderEvent = Extract<ServerEvent, { type: 'reminder' }>;
export type ReadAllEvent = Extract<ServerEvent, { type: 'readAll' }>;

/** One WebSocket per browser session; reconnects with backoff. Reports presence to the server. */
export function useLiveUpdates(enabled: boolean, onSnoozeEnded?: (ev: SnoozeEndedEvent) => void, onOutbox?: (ev: OutboxEvent) => void, onReadAll?: (ev: ReadAllEvent) => void, onReminder?: (ev: ReminderEvent) => void) {
  const qc = useQueryClient();
  const timer = useRef<number | null>(null);
  const snoozeEnded = useRef(onSnoozeEnded);
  snoozeEnded.current = onSnoozeEnded;
  const outbox = useRef(onOutbox);
  outbox.current = onOutbox;
  const readAll = useRef(onReadAll);
  readAll.current = onReadAll;
  const reminder = useRef(onReminder);
  reminder.current = onReminder;
  useEffect(() => {
    if (!enabled) return;
    let ws: WebSocket | null = null;
    let stopped = false;
    let backoff = 1000;
    let retry: number | null = null;
    let since: number | null = null;
    let withFolders = false;
    const refresh = (folders = false) => {
      withFolders ||= folders;
      since ??= Date.now();
      if (timer.current) window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => {
        // Reloading now would throw away the page on its way and ask for everything again: with
        // several mailboxes the requests would pile up on the server. One reload at the end is enough.
        if (qc.isFetching({ queryKey: ['messages'] }) && Date.now() - since! < 60_000) return refresh();
        since = null;
        // While actions are under way the last one to finish refetches; a list fetched now could
        // still show what they are removing.
        if (!actionsPending(qc)) void qc.invalidateQueries({ queryKey: ['messages'] });
        if (withFolders) void qc.invalidateQueries({ queryKey: ['folders'] });
        withFolders = false;
      }, 400);
    };
    // What just arrived goes on the device too, once the lists have been reloaded.
    let news: number | null = null;
    const newMail = () => {
      news ??= window.setTimeout(() => {
        news = null;
        void collect('news');
      }, 10_000);
    };
    const sendPresence = () => {
      if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: 'presence', active: isActive() } satisfies ClientEvent));
    };
    const presenceEvents = ['visibilitychange', 'focus', 'blur'] as const;
    for (const ev of presenceEvents) window.addEventListener(ev, sendPresence);
    const connect = () => {
      ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/ws`);
      ws.onopen = () => {
        backoff = 1000;
        sendPresence();
      };
      ws.onmessage = (e) => {
        const ev = JSON.parse(String(e.data)) as ServerEvent;
        if (ev.type === 'reset') void qc.resetQueries({ queryKey: ['messages'] });
        else if (ev.type === 'mailbox' || ev.type === 'changed') {
          refresh(true);
          if (ev.type === 'mailbox') newMail();
        }
        else if (ev.type === 'readAll') {
          refresh(true);
          readAll.current?.(ev);
        }
        else if (ev.type === 'threads') refresh();
        else if (ev.type === 'reads') {
          const suo = (m: { accountId: string; messageId: string | null }) => m.accountId === ev.accountId && m.messageId === ev.messageId;
          updateMessageLists(qc, (m) => (suo(m) ? { ...m, reads: ev.reads } : m));
          qc.setQueriesData<MessageDetail>({ queryKey: ['message'] }, (d) => (d && suo(d) ? { ...d, reads: ev.reads } : d));
          void qc.invalidateQueries({ queryKey: ['tracked'] });
        }
        else if (ev.type === 'snoozeEnded') snoozeEnded.current?.(ev);
        else if (ev.type === 'reminder') reminder.current?.(ev);
        else if (ev.type === 'outbox') {
          void qc.invalidateQueries({ queryKey: ['outbox'] });
          outbox.current?.(ev);
        }
      };
      ws.onclose = (e) => {
        if (stopped) return;
        // Session closed: no more attempts, back to sign-in.
        if (e.code === 4401) return void window.dispatchEvent(new Event(SCADUTA));
        retry = window.setTimeout(connect, backoff);
        backoff = Math.min(backoff * 2, 60_000);
      };
    };
    connect();
    return () => {
      stopped = true;
      for (const ev of presenceEvents) window.removeEventListener(ev, sendPresence);
      if (retry) window.clearTimeout(retry);
      if (news) window.clearTimeout(news);
      ws?.close();
    };
  }, [enabled, qc]);
}

/** The copy on this device: keeps it up to date, and notices when the server goes away and comes back. */
export function useCopy(enabled: boolean): void {
  const qc = useQueryClient();
  const away = useAway();
  const on = useOffline();
  useEffect(() => {
    if (!enabled || !on || away) return;
    // After the first lists, so as not to slow them down.
    const first = window.setTimeout(() => void collect(), 4_000);
    const every = window.setInterval(() => void collect(), 10 * 60_000);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(every);
    };
  }, [enabled, on, away]);
  useEffect(() => {
    const late = (r: MessageRef, d: MessageDetail) => qc.setQueryData(['message', refKey(r), 'auto'], d);
    lateMessages.add(late);
    return () => void lateMessages.delete(late);
  }, [qc]);
  const before = useRef(away);
  useEffect(() => {
    if (before.current !== away) {
      before.current = away;
      // Gone: the list starts again from the copy. Back: everything is asked again.
      void qc.invalidateQueries(away ? { queryKey: ['messages'] } : undefined);
    }
    if (!away) return;
    const knock = () => void api.knock().catch(() => {});
    const seen = () => document.visibilityState === 'visible' && knock();
    const every = window.setInterval(knock, 30_000);
    window.addEventListener('online', knock);
    document.addEventListener('visibilitychange', seen);
    return () => {
      window.clearInterval(every);
      window.removeEventListener('online', knock);
      document.removeEventListener('visibilitychange', seen);
    };
  }, [away, qc]);
}

export type ResolvedTheme = 'light' | 'dark';

export function useTheme(pref: Preferences['theme'] | undefined, accent: Preferences['accent'] = 'blue'): ResolvedTheme {
  const [system, setSystem] = useState<ResolvedTheme>(() =>
    window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
  );
  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const on = () => setSystem(mq.matches ? 'dark' : 'light');
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  }, []);
  const tema = !pref || pref === 'system' ? system : pref;
  const theme = TEMI[tema]?.base ?? system;
  // Applied during render (idempotent) so children that read CSS variables, such as the message
  // iframe palette, already see the new theme in the same render.
  if (document.documentElement.dataset.theme !== theme) document.documentElement.dataset.theme = theme;
  const root = document.documentElement;
  if (root.dataset.tema !== tema) root.dataset.tema = tema;
  if (accent === 'blue') delete root.dataset.accent;
  else if (root.dataset.accent !== accent) root.dataset.accent = accent;
  const stretto = useStretto();
  useEffect(() => {
    applyThemeColor(document, theme);
    // The phone's bars continue the colour next to them: the list on a phone, the background on a computer.
    const colore = getComputedStyle(document.documentElement).getPropertyValue(stretto ? '--surface' : '--bg').trim();
    if (colore) for (const meta of document.querySelectorAll('meta[name="theme-color"]')) meta.setAttribute('content', colore);
  }, [theme, tema, stretto]);
  return theme;
}

export interface ToastAction {
  label: string;
  run: () => void;
}
export interface Toast {
  id: number;
  text: string;
  error: boolean;
  actions: ToastAction[];
  /** Time (in ms) the message leaves: the notice shows the countdown in place of `text`. */
  parte?: number;
}

export function useToasts() {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);
  const push = useCallback(
    (text: string, error = false, action?: ToastAction | ToastAction[], ms?: number, parte?: number) => {
      const id = Date.now() + Math.random();
      setToasts((t) => [...t.filter((x, i) => x.parte || i >= t.length - 3), { id, text, error, actions: action ? [action].flat() : [], parte }]);
      window.setTimeout(() => dismiss(id), ms ?? (action ? 7000 : error ? 6000 : 3500));
      return id;
    },
    [dismiss],
  );
  return { toasts, push, dismiss };
}

const STRETTO = '(max-width: 860px)';
/** True when the page is as narrow as a phone: the same size as the style sheet. */
export const useStretto = () =>
  useSyncExternalStore(
    (cambia) => {
      const mq = window.matchMedia(STRETTO);
      mq.addEventListener('change', cambia);
      return () => mq.removeEventListener('change', cambia);
    },
    () => window.matchMedia(STRETTO).matches,
    () => false,
  );
