import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type {
  CalendarSource,
  ClientEvent,
  MessageAction,
  MessageDetail,
  MessageRef,
  MessageSummary,
  Preferences,
  ServerEvent,
} from '../../../shared/types';
import { api, EXPIRED, type MailboxSel } from './api';
import {
  actionsPending,
  fetchMessageList,
  runMessageAction,
  updateMessageLists,
  type ActionOutcome,
} from '../list/messageActions';
import { ZONE, viewDays, dayOf, period, previousView } from '../calendar/calendar';
import { closeNotifications } from './push';
import { THEMES } from '../appearance/themes';
import { categoryOf, uniqueUse } from './routing';
import { applyThemeColor } from '../appearance/themeColor';

export const useMe = () => useQuery({ queryKey: ['me'], queryFn: api.me, retry: false, staleTime: Infinity });
export const useAccounts = (enabled: boolean) =>
  useQuery({ queryKey: ['accounts'], queryFn: api.accounts, enabled, staleTime: 60_000 });
export const useFolders = (enabled: boolean) =>
  useQuery({ queryKey: ['folders'], queryFn: api.folders, enabled, staleTime: 30_000, refetchInterval: 120_000 });

/** Starred messages still unread. Under `folders`, so whatever refreshes the counts refreshes this one too. */
export const useStarredUnread = (enabled: boolean) =>
  useQuery({
    queryKey: ['folders', 'starred'],
    queryFn: api.starredUnread,
    enabled,
    staleTime: 30_000,
    refetchInterval: 120_000,
  }).data?.unread ?? 0;

/** Categories and how many messages each has; asked again sooner while the server is still reading. */
export const useTopics = (enabled: boolean) =>
  useQuery({
    queryKey: ['folders', 'topics'],
    queryFn: api.topics,
    enabled,
    staleTime: 30_000,
    refetchInterval: (q) => (q.state.data?.preparing ? 5_000 : 120_000),
  }).data;

export const useCalendars = (enabled: boolean) =>
  useQuery({ queryKey: ['calendars'], queryFn: api.calendars, enabled, staleTime: 5 * 60_000 });
/** Nothing on screen yet: take what the server has ready, the current events follow right after. */
const readEvents = (qc: QueryClient, from: string, to: string) =>
  api.events(from, to, ZONE, qc.getQueryData(['events', from, to]) === undefined);
export function useEvents(from: string, to: string, enabled: boolean) {
  const qc = useQueryClient();
  const q = useQuery({
    queryKey: ['events', from, to],
    queryFn: () => readEvents(qc, from, to),
    enabled,
    staleTime: 60_000,
    refetchInterval: 5 * 60_000,
    placeholderData: keepPreviousData,
  });
  const { refetch } = q;
  const old = !!q.data?.stale && !q.isPlaceholderData;
  useEffect(() => {
    if (old) void refetch();
  }, [old, from, to, refetch]);
  return q;
}

/** What the menu opens, read before the click and again now and then: calendar, newsletters, tracked messages. */
export function usePrepared(enabled: boolean) {
  const qc = useQueryClient();
  useEffect(() => {
    if (!enabled) return;
    const keep = { staleTime: 5 * 60_000, gcTime: 30 * 60_000 };
    const read = async () => {
      if (document.hidden) return;
      void qc.prefetchQuery({ queryKey: ['subscriptions'], queryFn: api.subscriptions, ...keep });
      void qc.prefetchQuery({ queryKey: ['tracked'], queryFn: api.tracked, ...keep });
      await qc.prefetchQuery({ queryKey: ['calendars'], queryFn: api.calendars, ...keep });
      if (!qc.getQueryData<CalendarSource[]>(['calendars'])?.some((f) => f.calendars.some((c) => c.visible))) return;
      const [from, a] = period(viewDays(previousView(), dayOf(new Date())));
      void qc.prefetchQuery({ queryKey: ['events', from, a], queryFn: () => readEvents(qc, from, a), ...keep });
    };
    // After the mail, which matters more.
    const first = window.setTimeout(read, 4000);
    const refresher = window.setInterval(read, 10 * 60_000);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(refresher);
    };
  }, [enabled, qc]);
}

/** Outbox: sends scheduled, cancellable or failed. */
export const useOutbox = (enabled: boolean) =>
  useQuery({ queryKey: ['outbox'], queryFn: api.outbox, enabled, staleTime: 30_000, refetchInterval: 60_000 });

export function useMessages(sel: MailboxSel, q: string, unread: boolean, enabled: boolean) {
  const qc = useQueryClient();
  const queryKey = [
    'messages',
    sel.accountId,
    sel.accountId || uniqueUse(sel.folder) || categoryOf(sel.folder) ? sel.folder : '',
    q,
    unread,
  ];
  const list = useInfiniteQuery({
    queryKey,
    // Nothing on screen yet: take what the server remembers, the real list follows right after.
    queryFn: ({ pageParam }) => {
      const state = qc.getQueryState(queryKey);
      const first = state?.data === undefined;
      // Slow mailboxes may come later only in pages being added: when reloading, their messages
      // would disappear from the screen for a moment.
      const adding = first || !!(state.fetchMeta as { fetchMore?: unknown } | null)?.fetchMore;
      return fetchMessageList(qc, () => api.messages(sel, pageParam, q, unread, pageParam === null && first, adding));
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
export type ReadAllEvent = Extract<ServerEvent, { type: 'readAll' }>;
export type ReminderEvent = Extract<ServerEvent, { type: 'reminder' }>;

/** One WebSocket per browser session; reconnects with backoff. Reports presence to the server. */
export function useLiveUpdates(
  enabled: boolean,
  onSnoozeEnded?: (ev: SnoozeEndedEvent) => void,
  onOutbox?: (ev: OutboxEvent) => void,
  onReadAll?: (ev: ReadAllEvent) => void,
  onReminder?: (ev: ReminderEvent) => void,
  onUnanswered?: () => void,
) {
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
  const unanswered = useRef(onUnanswered);
  unanswered.current = onUnanswered;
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
    const sendPresence = () => {
      if (ws?.readyState === WebSocket.OPEN)
        ws.send(JSON.stringify({ type: 'presence', active: isActive() } satisfies ClientEvent));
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
        else if (ev.type === 'mailbox' || ev.type === 'changed') refresh(true);
        else if (ev.type === 'readAll') {
          refresh(true);
          readAll.current?.(ev);
        } else if (ev.type === 'reminder') reminder.current?.(ev);
        else if (ev.type === 'threads') refresh();
        else if (ev.type === 'reads') {
          const isThatMail = (m: { accountId: string; messageId: string | null }) =>
            m.accountId === ev.accountId && m.messageId === ev.messageId;
          updateMessageLists(qc, (m) => (isThatMail(m) ? { ...m, reads: ev.reads } : m));
          qc.setQueriesData<MessageDetail>({ queryKey: ['message'] }, (d) =>
            d && isThatMail(d) ? { ...d, reads: ev.reads } : d,
          );
          void qc.invalidateQueries({ queryKey: ['tracked'] });
        } else if (ev.type === 'awaited') {
          void qc.invalidateQueries({ queryKey: ['awaited'] });
          if (ev.late) unanswered.current?.();
        } else if (ev.type === 'settings') void qc.invalidateQueries();
        else if (ev.type === 'snoozeEnded') snoozeEnded.current?.(ev);
        else if (ev.type === 'outbox') {
          void qc.invalidateQueries({ queryKey: ['outbox'] });
          // What left may have been a request to a newsletter to stop.
          if (ev.sent) for (const k of ['message', 'subscriptions']) void qc.invalidateQueries({ queryKey: [k] });
          outbox.current?.(ev);
        }
      };
      ws.onclose = (e) => {
        if (stopped) return;
        // Session closed: no more attempts, back to sign-in.
        if (e.code === 4401) return void window.dispatchEvent(new Event(EXPIRED));
        retry = window.setTimeout(connect, backoff);
        backoff = Math.min(backoff * 2, 60_000);
      };
    };
    connect();
    return () => {
      stopped = true;
      for (const ev of presenceEvents) window.removeEventListener(ev, sendPresence);
      if (retry) window.clearTimeout(retry);
      ws?.close();
    };
  }, [enabled, qc]);
}

export type ResolvedTheme = 'light' | 'dark';

export function useTheme(
  pref: Preferences['theme'] | undefined,
  accent: Preferences['accent'] = 'blue',
): ResolvedTheme {
  const [system, setSystem] = useState<ResolvedTheme>(() =>
    window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
  );
  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const on = () => setSystem(mq.matches ? 'dark' : 'light');
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  }, []);
  const chosenTheme = !pref || pref === 'system' ? system : pref;
  const theme = THEMES[chosenTheme]?.base ?? system;
  // Applied during render (idempotent) so children that read CSS variables, such as the message
  // iframe palette, already see the new theme in the same render.
  if (document.documentElement.dataset.theme !== theme) document.documentElement.dataset.theme = theme;
  const root = document.documentElement;
  if (root.dataset.tema !== chosenTheme) root.dataset.tema = chosenTheme;
  if (accent === 'blue') delete root.dataset.accent;
  else if (root.dataset.accent !== accent) root.dataset.accent = accent;
  const narrow = useNarrow();
  useEffect(() => {
    applyThemeColor(document, theme);
    // The phone's bars continue the colour next to them: the list on a phone, the background on a computer.
    const color = getComputedStyle(document.documentElement)
      .getPropertyValue(narrow ? '--surface' : '--bg')
      .trim();
    if (color)
      for (const meta of document.querySelectorAll('meta[name="theme-color"]')) meta.setAttribute('content', color);
  }, [theme, chosenTheme, narrow]);
  return theme;
}

export interface Toast {
  id: number;
  text: string;
  error: boolean;
  action?: { label: string; run: () => void };
  /** A second button, before `action`. */
  also?: Toast['action'];
  /** Time (in ms) the message leaves: the notice shows the countdown, then `text`. */
  leavesAt?: number;
}

export function useToasts() {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);
  const push = useCallback(
    (text: string, error = false, action?: Toast['action'], ms?: number, leavesAt?: number, also?: Toast['action']) => {
      const id = Date.now() + Math.random();
      setToasts((t) => [
        ...t.filter((x, i) => x.leavesAt || i >= t.length - 3),
        { id, text, error, action, leavesAt, also },
      ]);
      window.setTimeout(() => dismiss(id), ms ?? (action ? 7000 : error ? 6000 : 3500));
      return id;
    },
    [dismiss],
  );
  return { toasts, push, dismiss };
}

const NARROW_SCREEN = '(max-width: 860px)';
/** True when the page is as narrow as a phone: the same size as the style sheet. */
export const useNarrow = () =>
  useSyncExternalStore(
    (change) => {
      const mq = window.matchMedia(NARROW_SCREEN);
      mq.addEventListener('change', change);
      return () => mq.removeEventListener('change', change);
    },
    () => window.matchMedia(NARROW_SCREEN).matches,
    () => false,
  );
