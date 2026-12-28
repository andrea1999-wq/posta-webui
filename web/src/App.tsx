import { useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { AutosaveInfo, Category, MessageAction, MessageDetail, MessageRef, MessageSummary, OutboxItem, SendResult, SubscriptionSender, TrackedMessage, UndoInfo, Preferences } from '../../shared/types';
import { groupConversations, rowOf, type ConversationRow } from '../../shared/threads';
import { mergePages } from '../../shared/pages';
import { inboxUnread } from '../../shared/unread';
import { api, ApiError, SCADUTA, type MailboxSel } from './api';
import { AccountsDialog } from './components/AccountsDialog';
import { CalendarsDialog } from './components/CalendarsDialog';
import { CalendarView } from './components/CalendarView';
import { EventFromMessage } from './components/EventDialog';
import { scrivibili } from './components/Invite';
import { CollegaApp } from './components/ConnectApp';
import { Invito } from './components/Invitation';
import { Composer, type ComposerInit, type Traccia } from './components/Composer';
import { Login } from './components/Login';
import { conLeFoto } from './inlineImages';
import { MessageList } from './components/MessageList';
import { OpeningsDialog } from './components/OpeningsDialog';
import { Separatore } from './components/PaneDivider';
import { OutboxDialog } from './components/OutboxDialog';
import { quotableDetail, Reader, replyTarget, type ReplyKind } from './components/Reader';
import { SettingsDialog, type Tab as SettingsTab } from './components/SettingsDialog';
import { FOLDER_LABEL, Sidebar } from './components/Sidebar';
import { Conto } from './components/Countdown';
import { SubscriptionsDialog } from './components/SubscriptionsDialog';
import { useAccounts, useCalendars, useCopy, useFolders, useLiveUpdates, useMe, useMessageAction, useMessages, useOutbox, useStarredUnread, useTopics, useTheme, useToasts, type OutboxEvent, type ReadAllEvent, type ReminderEvent, type SnoozeEndedEvent } from './hooks';
import { PENDING_MAILTO_KEY, parseMailto, takeMailtoParam } from './mailto';
import { blankComposer, composerFor, composerForMailto, firmaDi } from './replies';
import { useRouter, type Location } from './router';
import { IOS_DA_INSTALLARE } from './ios';
import { forget } from './offline';
import { InstallHint } from './components/InstallHint';
import { disablePush, notificationTarget, registerServiceWorker, setAppBadge, syncPush } from './push';
import { CALENDAR, categoriaDi, daAprire, HOME, listRoute, usoUnica, type UsoUnica, openMessageFolder, parseLocation, versoSicurezza, versoUscita, viewKey, type Route, STELLE } from './routing';
import { updateSticky, withSticky } from './sticky';
import { removesFromList, swipeToAction, undoPlan, type Direction, type UndoStep } from './swipe';
import { versioneApp } from './devices';
import { appInAttesa } from './connectApp';
import { invitoInAttesa } from './invitation';
import { mancanti } from './accountForm';
import { conferma } from './dialogs';
import { esito } from './outcome';
import { azioneSpam } from './spam';
import { num, tr, usaLingua } from './language';
import { formatSnoozeTime } from './snooze';
import { smartSections } from './smart';
import { formatFullDate, refKey, toRef } from './util';

export function App() {
  const qc = useQueryClient();
  const me = useMe();
  const loggedIn = me.isSuccess;
  const theme = useTheme(me.data?.preferences.theme, me.data?.preferences.accent);
  const accountsQ = useAccounts(loggedIn);
  const accounts = useMemo(() => (loggedIn ? (accountsQ.data ?? []) : []), [accountsQ.data, loggedIn]);
  const accountMap = useMemo(() => new Map(accounts.map((a) => [a.id, a])), [accounts]);
  const folders = useFolders(loggedIn && accounts.length > 0);
  const outbox = useOutbox(loggedIn && accounts.length > 0);
  const starredUnread = useStarredUnread(loggedIn && accounts.length > 0);
  const { toasts, push, dismiss } = useToasts();
  useCopy(loggedIn && accounts.length > 0);

  // The server no longer recognises the session: check who we are again and the sign-in appears.
  useEffect(() => {
    if (!loggedIn) return;
    const on = () => void qc.invalidateQueries({ queryKey: ['me'] });
    window.addEventListener(SCADUTA, on);
    return () => window.removeEventListener(SCADUTA, on);
  }, [qc, loggedIn]);

  // The PC app says where it put a file: its window has no downloads bar of its own.
  useEffect(() => {
    const on = (e: Event) => {
      const { nome, dove, ok } = (e as CustomEvent<{ nome: string; dove: string; ok: boolean }>).detail;
      push(ok ? tr`${nome} salvato in ${dove}` : tr`Non riesco a salvare ${nome}. Controlla lo spazio e la cartella scelta nelle impostazioni.`, !ok);
    };
    window.addEventListener('posta-scaricato', on);
    return () => window.removeEventListener('posta-scaricato', on);
  }, [push]);

  const [invito, setInvito] = useState(invitoInAttesa);
  const [daCollegare, setDaCollegare] = useState(() => appInAttesa() !== null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [composer, setComposer] = useState<ComposerInit | null>(null);
  /** Bumped for every new composer, so it starts fresh even if the previous one looked alike. */
  const [composeId, setComposeId] = useState(0);
  const [lastOpenKey, setLastOpenKey] = useState<string | null>(null);
  const [snoozeSignal, setSnoozeSignal] = useState(0);
  const composerDirty = useRef(false);
  // The chosen language follows the user on every device. Changing it reloads the page: not while writing.
  const lingua = me.data?.preferences.language;
  useEffect(() => {
    if (lingua !== undefined && !composer) usaLingua(lingua);
  }, [lingua, composer]);
  const scartaScrittura = useRef(() => {});
  /** Entries pushed while the (non-modal) composer stayed open on top of them. */
  const composeNavs = useRef(0);

  // Browser Back/Forward: close the composer when leaving its entry; ignore stale overlay entries.
  const onPop = useCallback((prev: Location, next: Location) => {
    if (prev.state?.overlay === 'compose' && next.state?.overlay !== 'compose' && composerRef.current) {
      if (composerDirty.current) {
        // Stay: put the compose entry back, and leave it again only after a yes.
        router.current.reopen('compose');
        void conferma(tr`Buttare questo messaggio?`, tr`Butta via`, { pericolo: true }).then((si) => {
          if (!si || !composerRef.current) return;
          scartaScrittura.current();
          composerRef.current = null;
          setComposer(null);
          router.current.close('compose');
        });
        return;
      }
      scartaScrittura.current();
      setComposer(null);
    }
    composeNavs.current = Math.max(0, composeNavs.current - 1);
    if (next.state?.overlay === 'compose' && !composerRef.current) router.current.clear();
  }, []);
  const { loc, navigate, openOverlay, closeOverlay, clearOverlay, back } = useRouter(onPop);
  const composerRef = useRef(composer);
  composerRef.current = composer;
  const router = useRef({ reopen: openOverlay, clear: clearOverlay, close: closeOverlay });
  router.current = { reopen: openOverlay, clear: clearOverlay, close: closeOverlay };

  const route = loc.route;
  const overlay = loc.state?.overlay;
  const sel: MailboxSel = useMemo(() => ({ accountId: route.accountId, folder: route.folder }), [route.accountId, route.folder]);
  const query = route.q;
  /** What a mailbox calls its own sent, spam or trash folder. */
  const suaCartella = useCallback((accountId: string, uso: UsoUnica) => folders.data?.find((f) => f.accountId === accountId)?.folders.find((f) => f.specialUse === uso)?.path, [folders.data]);
  const openFolder = openMessageFolder(route, suaCartella);
  const open: MessageRef | null = useMemo(
    () => (route.open && openFolder ? { accountId: route.open.accountId, folder: openFolder, uid: route.open.uid, uidValidity: route.open.uidValidity } : null),
    [route, openFolder],
  );
  const dialog = overlay === 'settings' || overlay === 'accounts' || overlay === 'outbox' || overlay === 'calendars' || overlay === 'subscriptions' || overlay === 'openings' ? overlay : null;
  const view = overlay === 'nav' ? 'nav' : route.calendar ? 'calendar' : open ? 'reader' : 'list';

  useEffect(() => {
    if (open) setLastOpenKey(refKey(open));
  }, [open]);

  /** Navigate, keeping a non-modal composer open on top of the new entry. */
  const go = useCallback(
    (r: Route, replace = false) => {
      if (composerRef.current) composeNavs.current++;
      navigate(r, { replace, keepOverlay: !!composerRef.current });
    },
    [navigate],
  );

  // With a single account the unified views are just that account's folders.
  const effectiveSel = useMemo<MailboxSel>(
    () => {
      if (sel.accountId !== null || accounts.length !== 1) return sel;
      const uso = usoUnica(sel.folder);
      // Starred messages are in several folders even in one mailbox.
      if (uso === 'flagged' || categoriaDi(sel.folder)) return sel;
      const folder = uso ? suaCartella(accounts[0]!.id, uso) : 'INBOX';
      return folder ? { accountId: accounts[0]!.id, folder } : sel;
    },
    [sel, accounts, suaCartella],
  );
  const messagesQ = useMessages(effectiveSel, query, route.unread, loggedIn && accounts.length > 0);
  const serverMessages = useMemo(() => mergePages(messagesQ.data?.pages ?? []), [messagesQ.data]);

  // "Unread only": messages read in this view stay listed (dimmed) until the view changes or is
  // refreshed. Both the sticky keys and the last shown list are tied to the current view.
  const currentView = viewKey(route);
  const [sticky, setSticky] = useState<{ view: string; keys: Set<string> }>({ view: '', keys: new Set() });
  const lastShown = useRef<{ view: string; list: MessageSummary[] }>({ view: '', list: [] });
  const messages = useMemo(() => {
    if (!route.unread) return serverMessages;
    const keys = sticky.view === currentView ? sticky.keys : new Set<string>();
    const prev = lastShown.current.view === currentView ? lastShown.current.list : [];
    return withSticky(prev, serverMessages, keys, refKey);
  }, [serverMessages, sticky, currentView, route.unread]);
  useEffect(() => {
    lastShown.current = { view: currentView, list: messages };
  }, [currentView, messages]);
  const listErrors = messagesQ.data?.pages.at(-1)?.errors ?? [];
  const listPending = messagesQ.data?.pages.at(-1)?.pending ?? [];

  const currentFolders = effectiveSel.accountId ? folders.data?.find((f) => f.accountId === effectiveSel.accountId) : undefined;
  const folderInfo = currentFolders?.folders.find((f) => f.path === effectiveSel.folder);
  const unica = effectiveSel.accountId === null ? usoUnica(effectiveSel.folder) : undefined;
  const topics = useTopics(loggedIn && accounts.length > 0);
  const categoria = effectiveSel.accountId === null ? categoriaDi(effectiveSel.folder) : undefined;
  const tema = categoria ? topics?.topics.find((t) => t.id === categoria) : undefined;
  const isSentLike = unica === 'sent' || folderInfo?.specialUse === 'sent' || folderInfo?.specialUse === 'drafts';
  const inSnoozed = folderInfo?.specialUse === 'snoozed';
  const inDrafts = folderInfo?.specialUse === 'drafts';

  // One row per conversation, Gmail-style, including your replies found in Sent.
  const related = useMemo(() => messagesQ.data?.pages.flatMap((p) => p.related ?? []) ?? [], [messagesQ.data]);
  const grouped = useMemo(() => groupConversations(messages, related, { group: !inDrafts }), [messages, related, inDrafts]);

  // Smart mail: new mail in cards. What is opened from here stays in its card until
  // the view changes or refreshes, so the list doesn't jump while reading.
  const prefs = me.data?.preferences;
  const firma = useCallback((casella: string) => firmaDi(prefs, casella), [prefs]);
  const smart = !!prefs?.smartInbox && !query && !route.unread && effectiveSel.folder.toUpperCase() === 'INBOX';
  const [opened, setOpened] = useState<{ view: string; keys: Set<string> }>({ view: '', keys: new Set() });
  useEffect(() => {
    if (!open) return;
    const k = refKey(open);
    setOpened((o) => (o.view !== currentView ? { view: currentView, keys: new Set([k]) } : o.keys.has(k) ? o : { ...o, keys: new Set(o.keys).add(k) }));
  }, [open, currentView]);
  const wasNew = useRef(new Set<string>());
  const sections = useMemo(() => {
    if (!smart) return null;
    // Only messages seen as unread stay in the card: opening one already read doesn't move it.
    for (const r of grouped) if (!r.seen) for (const m of r.members) wasNew.current.add(refKey(m));
    const kept = opened.view === currentView ? opened.keys : new Set<string>();
    return smartSections(grouped, (r) => r.members.some((m) => kept.has(refKey(m)) && wasNew.current.has(refKey(m))));
  }, [smart, grouped, opened, currentView]);
  const rows = useMemo<ConversationRow[]>(() => sections?.flatMap((x) => x.rows) ?? grouped, [sections, grouped]);
  /** Actions on a conversation apply to all of its messages in the listed folder. */
  const expand = useCallback(
    (refs: MessageRef[]) => {
      const out = new Map<string, MessageRef>();
      for (const r of refs) {
        const row = rowOf(rows, r);
        const list = row && row.members.some((m) => refKey(m) === refKey(r)) ? row.members.map(toRef) : [r];
        for (const m of list) out.set(refKey(m), m);
      }
      return [...out.values()];
    },
    [rows],
  );

  // A snoozed message is back: say so while the app is open (phones get a notification instead).
  const onSnoozeEnded = useCallback(
    (ev: SnoozeEndedEvent) => {
      const text = tr`È tornato: ${`${ev.subject || tr`(senza oggetto)`}${ev.from ? ` (${ev.from})` : ''}`}`;
      const target = ev.uid && ev.uidValidity ? { accountId: ev.accountId, uidValidity: ev.uidValidity, uid: ev.uid } : null;
      push(text, false, target ? { label: tr`Apri`, run: () => go({ ...HOME, open: target }) } : undefined);
    },
    [push, go],
  );
  /** Messages sent from this page still waiting, with their notice: for these we tell when they really leave. */
  const inPartenza = useRef(new Map<string, number>());
  const viaConto = useCallback(
    (id: string) => {
      const avviso = inPartenza.current.get(id);
      if (avviso !== undefined) dismiss(avviso);
      return inPartenza.current.delete(id);
    },
    [dismiss],
  );
  const onOutboxEvent = useCallback(
    (ev: OutboxEvent) => {
      if (ev.assistant) push(tr`“${ev.assistant}” sta per spedire un messaggio: parte fra un minuto.`, false, { label: tr`Vedi`, run: () => openOverlay('outbox') }, 30_000);
      else if (ev.failed) {
        viaConto(ev.failed);
        push(tr`Messaggio non inviato: ${ev.error ?? tr`errore`}`, true, { label: tr`Vedi`, run: () => openOverlay('outbox') }, 12_000);
      } else if (ev.sent) {
        const mio = viaConto(ev.sent);
        if (ev.warning) push(tr`Inviato. ${ev.warning}`, true);
        else if (mio) push(tr`Inviato`);
      }
    },
    [push, openOverlay, viaConto],
  );
  const onReadAllEvent = useCallback(
    (ev: ReadAllEvent) => {
      for (const e of ev.errors) push(`${accountMap.get(e.accountId)?.name ?? ''}: ${e.error}`, true);
      if (ev.marked) push(ev.marked === 1 ? tr`Un messaggio segnato letto` : tr`${ev.marked} messaggi segnati letti`);
    },
    [push, accountMap],
  );
  // An appointment about to start: it stays in view for a while.
  const onReminder = useCallback(
    (ev: ReminderEvent) => {
      const u = new URL(ev.url, window.location.origin);
      push([ev.title, ev.body].filter(Boolean).join(' · '), false, [
        ...(ev.join ? [{ label: tr`Partecipa`, run: () => void window.open(ev.join!, '_blank', 'noopener,noreferrer') }] : []),
        { label: tr`Apri`, run: () => go(parseLocation(u.pathname, u.search)) },
      ], 60_000);
    },
    [push, go],
  );
  useLiveUpdates(loggedIn, onSnoozeEnded, onOutboxEvent, onReadAllEvent, onReminder);

  /** The message an appointment is being made from. */
  const [eventoDa, setEventoDa] = useState<MessageRef | null>(null);
  const conCalendario = scrivibili(useCalendars(loggedIn).data).length > 0;

  const [settingsTab, setSettingsTab] = useState<SettingsTab>('aspetto');
  const openSettings = useCallback(
    (tab: SettingsTab) => {
      setSettingsTab(tab);
      openOverlay('settings');
    },
    [openOverlay],
  );
  // Opened from a security alert when the page wasn't there yet.
  useEffect(() => {
    if (!loggedIn || !versoSicurezza(window.location.search)) return;
    window.history.replaceState(window.history.state, '', '/');
    openSettings('sicurezza');
  }, [loggedIn, openSettings]);
  // Opened from the alert of an assistant about to send.
  useEffect(() => {
    if (!loggedIn || !versoUscita(window.location.search)) return;
    window.history.replaceState(window.history.state, '', '/');
    openOverlay('outbox');
  }, [loggedIn, openOverlay]);

  // Notifications: register the service worker, keep this device's subscription current, and
  // follow taps on a notification while the app is already open.
  useEffect(() => {
    if (!loggedIn) return;
    registerServiceWorker();
    void syncPush().catch(() => {});
    const open = (url: unknown) => {
      const target = notificationTarget(url, window.location.origin);
      if (!target) return false;
      const u = new URL(target, window.location.origin);
      if (takeMailtoParam(u.search)) return false;
      if (versoSicurezza(u.search)) openSettings('sicurezza');
      else if (versoUscita(u.search)) openOverlay('outbox');
      else go(parseLocation(u.pathname, u.search));
      return true;
    };
    // From the PC and Android apps: if nobody answers (page not ready) they load the address themselves.
    const fromApp = (e: Event) => open((e as CustomEvent).detail) && e.preventDefault();
    const onMessage = (e: MessageEvent) => {
      const data = e.data as { type?: string; url?: unknown } | null;
      if (data?.type === 'open') open(data.url);
    };
    window.addEventListener('posta-apri', fromApp);
    navigator.serviceWorker?.addEventListener('message', onMessage);
    return () => {
      window.removeEventListener('posta-apri', fromApp);
      navigator.serviceWorker?.removeEventListener('message', onMessage);
    };
  }, [loggedIn, go, openSettings]);

  // Unread count across all inboxes on the app icon (installed app).
  useEffect(() => {
    if (folders.data) setAppBadge(inboxUnread(folders.data));
  }, [folders.data]);

  // Deep link to an account that doesn't exist (any more): back to the unified inbox, quietly.
  useEffect(() => {
    if (accountsQ.isSuccess && route.accountId && !accountMap.has(route.accountId)) {
      navigate(HOME, { replace: true });
      push(tr`Quella casella non c’è più.`);
    }
  }, [accountsQ.isSuccess, route.accountId, accountMap, navigate, push]);

  // UIDVALIDITY changed under an open cursor: start the list over.
  useEffect(() => {
    if (messagesQ.data?.pages.some((p) => p.reset)) void qc.resetQueries({ queryKey: ['messages'] });
  }, [messagesQ.data, qc]);

  // The apps read the title: while writing they don't update, or the message would be lost.
  useEffect(() => {
    // The PC and Android apps tell from this title that something is being written: it isn't visible there and isn't translated.
    document.title = !composer ? 'Posta' : versioneApp(navigator.userAgent) ? 'Posta – scrivi' : tr`Posta – scrivi`;
  }, [composer]);

  // First run: open the account dialog.
  useEffect(() => {
    if (loggedIn && accountsQ.isSuccess && accounts.length === 0) openOverlay('accounts');
  }, [loggedIn, accountsQ.isSuccess, accounts.length, openOverlay]);

  const runAction = useMessageAction(useCallback((m: string) => push(m, true), [push]));

  const folderTitle = effectiveSel.accountId
    ? ((folderInfo?.specialUse && FOLDER_LABEL[folderInfo.specialUse]) ?? folderInfo?.name ?? (effectiveSel.folder === 'INBOX' ? tr`Posta in arrivo` : effectiveSel.folder))
    : unica ? FOLDER_LABEL[unica]! : categoria ? (tema?.name ?? tr`Categoria`) : tr`Posta in arrivo`;
  const title = effectiveSel.accountId
    ? `${(folderInfo?.specialUse && FOLDER_LABEL[folderInfo.specialUse]) ?? folderInfo?.name ?? (effectiveSel.folder === 'INBOX' ? tr`Posta in arrivo` : effectiveSel.folder)}${accounts.length > 1 ? ` · ${accountMap.get(effectiveSel.accountId)?.name ?? ''}` : ''}`
    : unica ? FOLDER_LABEL[unica]! : categoria ? (tema?.name ?? tr`Categoria`) : tr`Tutte le caselle`;

  /** Opening a message pushes an entry; switching to another one while open replaces it. */
  const openMessage = (m: MessageSummary) => {
    go({ ...route, open: daAprire(route, m) }, !!route.open);
  };
  const setOpenRef = (r: MessageRef | null) => go({ ...route, open: r ? daAprire(route, r) : null }, true);

  /** Move the selection to the neighbour of `ref`'s row (after archive/delete or j/k). */
  const rowIndex = useCallback(
    (ref: MessageRef) => {
      const row = rowOf(rows, ref);
      return row ? rows.indexOf(row) : -1;
    },
    [rows],
  );
  const neighbour = useCallback(
    (ref: MessageRef, dir: 1 | -1) => {
      const i = rowIndex(ref);
      return i === -1 ? null : (rows[i + dir] ?? rows[i - dir] ?? null);
    },
    [rows, rowIndex],
  );

  const runUndo = useCallback(
    async (steps: UndoStep[]) => {
      for (const step of steps) await runAction(step.refs, step.action);
      push(tr`Annullato`);
    },
    [runAction, push],
  );

  const act = useCallback(
    async (picked: MessageRef[], action: MessageAction) => {
      const refs = expand(picked);
      // Snoozing again from the Snoozed folder only changes the time; the message stays.
      const removes = removesFromList(action) && !(action.type === 'snooze' && inSnoozed);
      if (removes && open && refs.some((r) => refKey(r) === refKey(open))) {
        const next = neighbour(open, 1);
        if (next && !refs.some((r) => refKey(r) === refKey(next))) setOpenRef(toRef(next));
        else back(listRoute(route));
      }
      if (removes) setChecked(new Set());
      if (route.unread) {
        const view = viewKey(route);
        setSticky((s) => ({ view, keys: updateSticky(s.view === view ? s.keys : new Set(), refs.map(refKey), action) }));
      }
      const res = await runAction(refs, action);
      if (!res.ok) return;
      const n = picked.length;
      const conversations = refs.length > picked.length;
      const label =
        action.type === 'archive' || action.type === 'unsnooze' ? esito(action.type, n, conversations)
          : action.type === 'delete' ? esito(res.result?.permanent ? 'forever' : 'delete', n, conversations)
          : action.type === 'move' ? esito('move', n, conversations, action.destination)
          : action.type === 'snooze' ? esito('snooze', n, conversations, formatSnoozeTime(action.until)) : null;
      for (const f of res.result?.createdFolders ?? []) push(tr`Ho creato la cartella "${f}".`);
      const undo = res.undo;
      if (label) push(label, false, undo ? { label: tr`Annulla§disfa`, run: () => void runUndo(undo) } : undefined);
      else if (undo && picked.length > 1) push(esito('update', n, conversations), false, { label: tr`Annulla§disfa`, run: () => void runUndo(undo) });
      return undo;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [open, neighbour, expand, runAction, runUndo, route, back, push, inSnoozed],
  );

  /** Marks as read everything unread in a folder (or in every inbox), even if it isn't in the list. */
  const readAll = async (where: MailboxSel) => {
    // Asked twice, wherever it was touched: it can change tens of thousands of messages.
    const uso = where.accountId ? undefined : usoUnica(where.folder);
    const id = where.accountId ? undefined : categoriaDi(where.folder);
    const dove = where.accountId ? accountMap.get(where.accountId)?.name : uso ? FOLDER_LABEL[uso] : id ? topics?.topics.find((t) => t.id === id)?.name : tr`Tutte le caselle`;
    if (!(await conferma(tr`Segnare tutto come letto?`, tr`Segna letti`, { testo: dove }))) return;
    if (!(await conferma(tr`Confermi di nuovo?`, tr`Sì, segna tutto`, { testo: tr`Vale anche per le mail che non vedi nell'elenco. Se sono migliaia può volerci qualche minuto, e allora non si può annullare.`, pericolo: true }))) return;
    push(tr`Segno tutto come letto: ti avviso quando ho finito`);
    try {
      const r = await api.readAll({ accountId: where.accountId, folder: where.folder });
      if (r.pending) return;
      const refs = r.marked.flatMap(({ uids, ...m }) => uids.map((uid) => ({ ...m, uid })));
      const steps: UndoStep[] = [];
      for (let i = 0; i < refs.length; i += 1000) steps.push({ refs: refs.slice(i, i + 1000), action: { type: 'seen', value: false } });
      for (const e of r.errors) push(`${accountMap.get(e.accountId)?.name ?? ''}: ${e.error}`, true);
      if (refs.length) push(refs.length === 1 ? tr`Un messaggio segnato letto` : tr`${refs.length} messaggi segnati letti`, false, { label: tr`Annulla§disfa`, run: () => void runUndo(steps) }, 12_000);
      else if (!r.errors.length) push(tr`Non c'era niente da leggere`);
    } catch (err) {
      push((err as Error).message, true);
    }
    for (const queryKey of [['messages'], ['message'], ['folders']]) void qc.invalidateQueries({ queryKey });
  };

  /** All of a sender's list mail to the trash, in pieces. Even if it stops halfway, what has moved can be undone. */
  const trashSender = async (s: SubscriptionSender) => {
    const undo: UndoInfo[] = [];
    let moved = 0;
    const rileggi = () => [['messages'], ['message'], ['folders'], ['subscriptions']].forEach((queryKey) => void qc.invalidateQueries({ queryKey }));
    try {
      for (;;) {
        const r = await api.trashSubscription(s.accountId, s.address);
        undo.push(...r.undo);
        moved += r.moved;
        if (!r.moved || !r.remaining) break;
      }
    } catch (err) {
      push((err as Error).message, true);
    }
    const steps = undoPlan({ type: 'delete' }, [], { undo, permanent: false, createdFolders: [] }, () => undefined);
    if (moved) push(moved === 1 ? tr`Una mail nel cestino` : tr`${num(moved)} mail nel cestino`, false, steps ? { label: tr`Annulla§disfa`, run: () => void runUndo(steps).then(rileggi) } : undefined, 15_000);
    rileggi();
  };

  /** Swipe actions: same as toolbar actions, with an undo toast for read/flag toggles too. */
  const swipeFor = (dir: Direction) => (dir === 'left' ? prefs?.swipeLeft : prefs?.swipeRight) ?? 'none';
  const isTrash = (m: MessageRef) =>
    folders.data?.find((f) => f.accountId === m.accountId)?.folders.find((f) => f.path === m.folder)?.specialUse === 'trash';
  /** From the trash deletion is forever: ask first. */
  const askDelete = async (refs: MessageRef[]) => !refs.some(isTrash) || conferma(refs.length === 1 ? tr`Eliminare per sempre?` : tr`Eliminare per sempre ${refs.length} messaggi?`, tr`Elimina`, { pericolo: true });
  const actAsked = async (refs: MessageRef[], action: MessageAction) => (action.type !== 'delete' || (await askDelete(refs)) ? act(refs, action) : undefined);
  const onSwipe = async (m: MessageSummary, dir: Direction) => {
    const action = swipeToAction(swipeFor(dir), m);
    if (!action) return;
    const undo = await act([toRef(m)], action);
    if (!removesFromList(action) && undo) {
      const text =
        action.type === 'seen' ? (action.value ? tr`Segnato letto` : tr`Segnato da leggere`) : action.type === 'flagged' ? (action.value ? tr`Contrassegnato` : tr`Contrassegno tolto`) : tr`Fatto`;
      push(text, false, { label: tr`Annulla§disfa`, run: () => void runUndo(undo) });
    }
  };


  const startCompose = useCallback(
    (init: ComposerInit) => {
      setComposer(init);
      setComposeId((n) => n + 1);
      composerDirty.current = false;
      composeNavs.current = 0;
      openOverlay('compose');
    },
    [openOverlay],
  );
  const compose = () => {
    const account = (effectiveSel.accountId && accountMap.get(effectiveSel.accountId)) || accounts[0];
    if (account) startCompose(blankComposer(account, firma(account.id)));
  };
  /** Compose from a mailto: link, from the mailbox it came from, the current one or the first one. */
  const composeMailto = useCallback(
    async (mailto: string, casella?: string) => {
      const fields = parseMailto(mailto);
      const account = (casella && accountMap.get(casella)) || (effectiveSel.accountId && accountMap.get(effectiveSel.accountId)) || accounts[0];
      if (!fields || !account) return;
      if (composerRef.current && composerDirty.current && !(await conferma(tr`Buttare il messaggio che stai scrivendo?`, tr`Butta via`, { pericolo: true }))) return;
      if (composerRef.current) scartaScrittura.current();
      startCompose(composerForMailto(fields, account, firma(account.id)));
    },
    [effectiveSel.accountId, accountMap, accounts, startCompose, firma],
  );
  // Opened for a mailto: link (see main.tsx): compose once signed in and there is an account.
  useEffect(() => {
    if (!loggedIn || !accountsQ.isSuccess || accounts.length === 0) return;
    const pending = sessionStorage.getItem(PENDING_MAILTO_KEY);
    if (!pending) return;
    sessionStorage.removeItem(PENDING_MAILTO_KEY);
    void composeMailto(pending);
  }, [loggedIn, accountsQ.isSuccess, accounts.length, composeMailto]);
  /** The very message; its subject is only searched for when the mailbox doesn't find it (some servers change the Message-ID). */
  const showTracked = async (m: TrackedMessage) => {
    try {
      const u = new URL((await api.trackedPage(m)).url, window.location.origin);
      go(parseLocation(u.pathname, u.search));
    } catch {
      go({ ...HOME, accountId: m.accountId, folder: suaCartella(m.accountId, 'sent') ?? 'Sent', q: m.subject ?? '' });
    }
  };

  // The apps have no new tabs: an address tapped in a message opens the composer here.
  useEffect(() => {
    const fromApp = (e: Event) => {
      const target = notificationTarget((e as CustomEvent).detail, window.location.origin);
      const m = target && takeMailtoParam(new URL(target, window.location.origin).search);
      if (!m) return;
      e.preventDefault();
      if (m.mailto) void composeMailto(m.mailto);
    };
    window.addEventListener('posta-apri', fromApp);
    return () => window.removeEventListener('posta-apri', fromApp);
  }, [composeMailto]);
  const reply = useCallback(
    (kind: ReplyKind, d: MessageDetail) => {
      const account = accountMap.get(d.accountId);
      if (account) startCompose(composerFor(kind, d, account, firma(account.id)));
    },
    [accountMap, startCompose, firma],
  );

  // Messages left halfway when the window closed suddenly: offered at opening, one at a time.
  const [rimasti, setRimasti] = useState<AutosaveInfo[]>([]);
  const aMeta = rimasti[0];
  useEffect(() => {
    if (loggedIn) api.autosaves().then(setRimasti, () => {});
    // Session ended while writing: after signing in the text is recovered from the autosave.
    else setComposer(null);
  }, [loggedIn]);
  const togliRimasto = (x: AutosaveInfo) => setRimasti((l) => l.filter((y) => y.id !== x.id));
  const riprendi = async (x: AutosaveInfo) => {
    try {
      const { files, ...m } = await api.autosave(x.id);
      const account = accountMap.get(m.accountId) ?? accounts[0];
      if (!account) return;
      startCompose({ ...m, accountId: account.id, autosave: x.id });
      if (files.length) push(tr`Allegati da rimettere: ${files.join(', ')}`, false, undefined, 12_000);
      togliRimasto(x);
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) togliRimasto(x);
      push((err as Error).message, true);
    }
  };
  const eliminaAMeta = async (x: AutosaveInfo) => {
    if (!(await conferma(tr`Eliminare questo messaggio non finito?`, tr`Elimina`, { pericolo: true }))) return;
    await api.deleteAutosave(x.id).then(() => togliRimasto(x), (err: Error) => push(err.message, true));
  };

  /** Close the composer from its own UI without leaving a dead history entry. */
  const closeComposer = () => {
    // The browser may go back before React has drawn again: after a send it must not ask whether to discard.
    composerRef.current = null;
    composerDirty.current = false;
    setComposer(null);
    if (overlay === 'compose') {
      if (composeNavs.current === 0) closeOverlay('compose');
      else clearOverlay();
    }
  };

  const refreshMail = useCallback(() => {
    void qc.invalidateQueries({ queryKey: ['messages'] });
    void qc.invalidateQueries({ queryKey: ['folders'] });
  }, [qc]);

  /** Operation on the outbox: if the message left meanwhile, we say so. */
  const outboxAction = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
    } catch (err) {
      push((err as Error).message, true);
    }
    await qc.invalidateQueries({ queryKey: ['outbox'] });
  };
  /** Stops a send and reopens the message, which has gone back to Drafts. */
  const backToDraft = (id: string, accountId: string, answering: MessageRef | null, traccia: Traccia = 'no') =>
    outboxAction(async () => {
      const { draft } = await api.cancelSend(id);
      viaConto(id);
      refreshMail();
      const account = accountMap.get(accountId);
      if (!draft || !account || (composerRef.current && composerDirty.current)) return void push(tr`Invio annullato: il messaggio è in Bozze.`);
      const d = await conLeFoto(qc, await api.message(draft, 'block'));
      startCompose({ ...composerFor('editDraft', d, account), answering, traccia });
      push(tr`Invio annullato`);
    });
  const onSent = (res: SendResult, answering: MessageRef | null, traccia: Traccia) => {
    refreshMail();
    const q = res.queued;
    if (!q) return push(res.warning ? tr`Inviato. ${res.warning}` : tr`Inviato`, !!res.warning);
    void qc.invalidateQueries({ queryKey: ['outbox'] });
    const from = composer?.accountId;
    const undo = () => {
      const item = qc.getQueryData<OutboxItem[]>(['outbox'])?.find((i) => i.id === q.id);
      void backToDraft(q.id, item?.accountId ?? from ?? accounts[0]!.id, answering, traccia);
    };
    if (q.scheduled) push(tr`Parte ${formatSnoozeTime(q.sendAt)}`, false, { label: tr`Annulla§disfa`, run: undo });
    else {
      // Never more than the chosen wait, even if the device's clock is behind.
      const ms = Math.min(Math.max(1000, new Date(q.sendAt).getTime() - Date.now()), me.data!.preferences.undoSendSeconds * 1000);
      inPartenza.current.set(q.id, push('', false, [{ label: tr`Annulla§disfa`, run: undo }, { label: tr`Invia ora`, run: () => void outboxAction(() => api.sendNow(q.id)) }], ms, Date.now() + ms));
    }
  };

  const setCategory = async (address: string, category: Category | null) => {
    try {
      await api.setCategory(address, category);
      push(category ? tr`Fatto: vale anche per i prossimi messaggi.` : tr`Deciderò dal contenuto dei messaggi.`);
      await qc.invalidateQueries({ queryKey: ['messages'] });
    } catch (err) {
      push((err as Error).message, true);
    }
  };

  /** Settings, at one of the boxes of the filters page. */
  const versoImpostazioni = (sezione: string) => {
    openSettings('filtri');
    window.setTimeout(() => document.getElementById(sezione)?.scrollIntoView({ block: 'start' }), 350);
  };

  const setTopic = async (m: MessageRef, id: string | null, mittente: boolean) => {
    try {
      const t = await api.setTopic([m], id, mittente);
      qc.setQueryData(['folders', 'topics'], t);
      const nome = t.topics.find((x) => x.id === id)?.name;
      push(nome ? tr`Spostata nella categoria “${nome}”.` : tr`Tolta dalle categorie.`);
      await qc.invalidateQueries({ queryKey: ['messages'] });
    } catch (err) {
      push((err as Error).message, true);
    }
  };

  // The open message is gone (deleted elsewhere) or its folder's UIDVALIDITY changed: fall back to
  // the list with a quiet notice.
  const onGone = useCallback(
    (stale: boolean) => {
      navigate(listRoute(route), { replace: true, keepOverlay: true });
      push(stale ? tr`La cartella è cambiata sul server: ho ricaricato l’elenco.` : tr`Quel messaggio non c’è più.`);
      if (stale) void qc.resetQueries({ queryKey: ['messages'] });
    },
    [navigate, route, push, qc],
  );

  // Keyboard shortcuts (ignored while typing).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (composer || dialog || route.calendar || e.metaKey || e.ctrlKey || e.altKey) return;
      if (t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName)) return;
      const cur = open ? rowOf(rows, open) : undefined;
      switch (e.key) {
        case 'j':
        case 'k': {
          const next = open ? neighbour(open, e.key === 'j' ? 1 : -1) : rows[0];
          if (next && (!open || next !== cur)) {
            const idx = rows.indexOf(next);
            const curIdx = open ? rowIndex(open) : -1;
            if (!open || (e.key === 'j' ? idx > curIdx : idx < curIdx)) {
              if (open) setOpenRef(toRef(next));
              else openMessage(next);
            }
          }
          break;
        }
        case 'c':
          compose();
          break;
        case 'e':
          if (open) void act([open], { type: 'archive' });
          break;
        case 'b':
          if (open) setSnoozeSignal((n) => n + 1);
          break;
        case '#':
        case 'Delete':
          if (open) void actAsked([open], { type: 'delete' });
          break;
        case '!': {
          const spam = open && azioneSpam(folders.data?.find((f) => f.accountId === open.accountId), open.folder);
          if (open && spam) void act([open], spam.action);
          break;
        }
        case 's':
          if (open && cur) void act([open], { type: 'flagged', value: !cur.flagged });
          break;
        case 'u':
          if (open) void act([open], { type: 'seen', value: false });
          break;
        case 'r':
        case 'a':
        case 'f': {
          if (!open) break;
          const d = qc.getQueryData<MessageDetail>(['message', refKey(replyTarget(cur, open)), 'auto']);
          const kind = e.key === 'r' ? 'reply' : e.key === 'a' ? 'replyAll' : 'forward';
          if (d) void quotableDetail(qc, d).then((quoted) => reply(kind, quoted), (err: Error) => push(err.message, true));
          break;
        }
        case 'Escape':
          setChecked(new Set());
          break;
        default:
          return;
      }
      e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  if (me.isLoading) {
    return (
      <div className="center">
        <div className="spinner" />
      </div>
    );
  }
  if (me.error instanceof ApiError && me.error.status === 401) return invito ? <Invito codice={invito} chiudi={() => setInvito(null)} /> : <Login />;
  // Once open, a passing error doesn't take the page away: something may be half written.
  if (!me.data) return <div className="center error-text">{tr`Server non raggiungibile: ${me.error?.message ?? ''}`}</div>;

  if (invito) return <Invito codice={invito} dentro={me.data!.name} chiudi={() => setInvito(null)} />;
  if (daCollegare) return <CollegaApp nome={me.data!.name} chiudi={() => setDaCollegare(false)} />;

  const logout = async () => {
    // Stop this device's notifications along with the session.
    await disablePush().catch(() => {});
    setAppBadge(0);
    // The copy goes first: even if the server doesn't answer, nothing stays here.
    await forget();
    try {
      const { redirect } = await api.logout();
      await forget();
      qc.clear();
      window.location.href = redirect;
    } catch (e) {
      push((e as Error).message, true);
    }
  };

  const salvaPreferenze = (cambi: Partial<Preferences>) => {
    const before = me.data!;
    const next = { ...before.preferences, ...cambi };
    qc.setQueryData(['me'], { ...before, preferences: next });
    api.savePreferences(next).catch((e: Error) => {
      push(e.message, true);
      void qc.invalidateQueries({ queryKey: ['me'] });
    });
  };

  return (
    <div className="app" data-view={view}>
      <Sidebar
        accounts={accounts}
        folders={folders.data}
        starredUnread={starredUnread}
        topics={topics}
        onTopics={() => versoImpostazioni('categorie')}
        sel={effectiveSel}
        onSelect={(s) => {
          setChecked(new Set());
          // From the phone drawer, the folder replaces the drawer entry: Back then returns to the
          // previous folder rather than reopening the drawer.
          const r: Route = { accountId: s.accountId, folder: s.folder, q: '', unread: false, open: null };
          if (overlay === 'nav') navigate(r, { replace: true });
          else go(r);
        }}
        calendar={!!route.calendar}
        onCalendar={() => {
          if (overlay === 'nav') navigate(CALENDAR, { replace: true });
          else if (!route.calendar) go(CALENDAR);
        }}
        onSubscriptions={() => openOverlay('subscriptions')}
        onOpenings={() => openOverlay('openings')}
        onReadAll={(s) => void readAll(s)}
        onCompose={compose}
        onAccounts={() => openOverlay('accounts')}
        onSettings={() => openSettings('aspetto')}
        accent={me.data!.preferences.accent}
        onAccent={(accent) => salvaPreferenze({ accent })}
        outbox={{ count: outbox.data?.length ?? 0, failed: !!outbox.data?.some((i) => i.state === 'failed') }}
        onOutbox={() => openOverlay('outbox')}
        onLogout={() => void logout()}
        userLabel={me.data!.name || me.data!.email}
      />
      <Separatore quale="menu" />
      <div className="velo" aria-hidden="true" onClick={() => closeOverlay('nav')} />
      {route.calendar ? (
        <CalendarView day={route.day} onMenu={() => openOverlay('nav')} onManage={() => openOverlay('calendars')} onToast={push} />
      ) : (
        <>
          <MessageList
            title={title}
            folderTitle={folderTitle}
            accountTitle={effectiveSel.accountId ? (accountMap.get(effectiveSel.accountId)?.name ?? '') : tr`Tutte le caselle`}
            onMenu={() => openOverlay('nav')}
            starredUnread={unica === 'flagged' ? 0 : starredUnread}
            onStarred={() => go({ ...HOME, folder: STELLE })}
            onStarRules={unica === 'flagged' ? () => versoImpostazioni('regole-stelle') : undefined}
            onCalendar={() => go(CALENDAR)}
            smartOn={me.data!.preferences.smartInbox}
            onSmart={(smartInbox) => salvaPreferenze({ smartInbox })}
            unread={unica === 'flagged' ? starredUnread : categoria ? tema?.unread : isSentLike || unica ? undefined : effectiveSel.accountId ? (folderInfo?.unread ?? undefined) : folders.data && inboxUnread(folders.data)}
            unified={effectiveSel.accountId === null}
            isSentLike={isSentLike}
            accounts={accountMap}
            folders={folders.data}
            messages={rows}
            sections={sections}
            contactPhotos={me.data!.preferences.contactPhotos}
            onCompose={compose}
            onRows={(list, action) => void actAsked(list.map(toRef), action)}
            loading={messagesQ.isLoading && accounts.length > 0}
            fetchingMore={messagesQ.isFetchingNextPage}
            hasMore={!!messagesQ.hasNextPage}
            busy={messagesQ.isFetchingNextPage || messagesQ.isLoading || !!messagesQ.data?.pages[0]?.stale}
            pending={listPending}
            errors={listErrors}
            listError={messagesQ.error ? (messagesQ.error as Error).message : null}
            openKey={open ? refKey(open) : null}
            checked={checked}
            query={query}
            onQuery={(q) => {
              if (q === route.q) return;
              setChecked(new Set());
              go({ ...route, q, open: null });
            }}
            onOpen={openMessage}
            onCheck={(m, on) =>
              setChecked((c) => {
                const n = new Set(c);
                if (on) n.add(refKey(m));
                else n.delete(refKey(m));
                return n;
              })
            }
            onCheckAll={(on) => setChecked(on ? new Set(rows.map(refKey)) : new Set())}
            onLoadMore={() => {
              // Whoever scrolls comes first: a reload under way is interrupted and done again afterwards.
              const interrupted = messagesQ.isFetching && !messagesQ.isFetchingNextPage;
              void messagesQ.fetchNextPage().then(() => {
                if (interrupted) void qc.invalidateQueries({ queryKey: ['messages'] }, { cancelRefetch: false });
              });
            }}
            unreadOnly={route.unread}
            onUnreadOnly={(on) => {
              setChecked(new Set());
              go({ ...route, unread: on, open: null });
            }}
            onReadAll={() => void readAll(effectiveSel)}
            onRefresh={() => {
              // An explicit refresh also lets read messages leave the unread-only list.
              setSticky({ view: '', keys: new Set() });
              setOpened({ view: '', keys: new Set() });
              api.requestFresh();
              void qc.invalidateQueries({ queryKey: ['messages'] });
              void qc.invalidateQueries({ queryKey: ['folders'] });
            }}
            onBulk={(action) => void actAsked(rows.filter((m) => checked.has(refKey(m))).map(toRef), action)}
            lastOpenKey={lastOpenKey}
            swipeLeft={prefs?.swipeLeft ?? 'none'}
            swipeRight={prefs?.swipeRight ?? 'none'}
            swipeRemoves={(m, d) => {
              const a = swipeToAction(swipeFor(d), m);
              return !!a && removesFromList(a);
            }}
            confirmSwipe={async (m, d) => swipeFor(d) !== 'delete' || askDelete([m])}
            onSwipe={(m, d) => void onSwipe(m, d)}
          />
          <Separatore quale="lista" />
          <Reader
            openRef={open}
            conversation={open ? rowOf(rows, open) : undefined}
            account={open ? accountMap.get(open.accountId) : undefined}
            multipleAccounts={accounts.length > 1}
            folders={open ? folders.data?.find((f) => f.accountId === open.accountId) : undefined}
            isDrafts={
              !!open &&
              folders.data?.find((f) => f.accountId === open.accountId)?.folders.find((f) => f.path === open.folder)?.specialUse === 'drafts'
            }
            theme={theme}
            markReadOnOpen={me.data!.preferences.markReadOnOpen}
            contactPhotos={me.data!.preferences.contactPhotos}
            onAction={(refs, a) => void actAsked(refs, a)}
            topics={topics?.on ? topics.topics : undefined}
            onTopic={(m, id, mittente) => void setTopic(m, id, mittente)}
            onCategory={smart ? (address, category) => void setCategory(address, category) : undefined}
            snoozeSignal={snoozeSignal}
            onReply={reply}
            onMailto={(m) => void composeMailto(m, open?.accountId)}
            onBack={() => back(listRoute(route))}
            onGone={open ? onGone : () => {}}
            onEvento={conCalendario ? setEventoDa : undefined}
          />
        </>
      )}
      {eventoDa && (
        <EventFromMessage
          msgRef={eventoDa}
          onClose={(detto) => {
            setEventoDa(null);
            if (detto) push(detto, false, { label: tr`Vedi`, run: () => go(CALENDAR) });
          }}
        />
      )}
      {composer && (
        <Composer
          key={composeId}
          init={composer}
          accounts={accounts}
          firma={firma}
          onClose={closeComposer}
          dirtyRef={composerDirty}
          discardRef={scartaScrittura}
          onToast={push}
          undoSeconds={me.data!.preferences.undoSendSeconds}
          onChanged={refreshMail}
          onSent={onSent}
        />
      )}
      {dialog === 'accounts' && <AccountsDialog accounts={accounts} defaults={me.data!.accountDefaults} accessi={me.data!.oauth} gestore={me.data!.manager} onConfigura={() => { closeOverlay('accounts'); openSettings('accessi'); }} startWithNew={accounts.length === 0} onClose={() => closeOverlay('accounts')} />}
      {dialog === 'calendars' && <CalendarsDialog accounts={accounts} accessi={me.data!.oauth} onClose={() => closeOverlay('calendars')} />}
      {dialog === 'settings' && <SettingsDialog key={settingsTab} prefs={me.data!.preferences} hasPassword={me.data!.hasPassword} version={me.data!.version} gestore={me.data!.manager} mancano={mancanti(me.data!.oauth)} initialTab={settingsTab} onClose={() => closeOverlay('settings')} />}
      {dialog === 'subscriptions' && (
        <SubscriptionsDialog
          accounts={accountMap}
          contactPhotos={me.data!.preferences.contactPhotos}
          onMailto={(m, c) => void composeMailto(m, c)}
          onShow={(s) => go({ ...HOME, accountId: s.accountId, q: s.address })}
          onTrash={trashSender}
          onToast={push}
          onClose={() => closeOverlay('subscriptions')}
        />
      )}
      {dialog === 'openings' && (
        <OpeningsDialog
          accounts={accountMap}
          onShow={(m) => void showTracked(m)}
          onClose={() => closeOverlay('openings')}
        />
      )}
      {dialog === 'outbox' && (
        <OutboxDialog
          items={outbox.data ?? []}
          accounts={accountMap}
          onClose={() => closeOverlay('outbox')}
          onEdit={(i) => backToDraft(i.id, i.accountId, null)}
          onSendNow={(i) => outboxAction(() => api.sendNow(i.id))}
          onDiscard={async (i) => {
            const che = i.subject || tr`(senza oggetto)`;
            const sicuro = await (i.state === 'sent' ? conferma(tr`“${che}” è già partito. Rinunciare alla copia in Inviati?`, tr`Rinuncia alla copia`) : conferma(tr`Eliminare “${che}” senza inviarlo?`, tr`Elimina`, { pericolo: true }));
            if (sicuro) await outboxAction(async () => {
              await api.discardSend(i.id);
              viaConto(i.id);
            });
          }}
        />
      )}
      {IOS_DA_INSTALLARE && view === 'list' && !dialog && !composer && <InstallHint />}
      <div className="toast-stack" role="status" aria-live="polite">
        {aMeta && !composer && (
          <div className="toast">
            <span>
              {tr`Non avevi finito di scrivere “${aMeta.subject || aMeta.to || tr`senza oggetto`}” (${formatFullDate(aMeta.updatedAt)})`}
            </span>
            <button onClick={() => void riprendi(aMeta)}>{tr`Riprendi`}</button>
            <button onClick={() => void eliminaAMeta(aMeta)}>{tr`Elimina`}</button>
          </div>
        )}
        {toasts.map((t) => (
          <div key={t.id} className={`toast ${t.error ? 'error' : ''}`}>
            <span>{t.parte ? <Conto parte={t.parte} /> : t.text}</span>
            {t.actions.map((a) => (
              <button
                key={a.label}
                onClick={() => {
                  dismiss(t.id);
                  a.run();
                }}
              >
                {a.label}
              </button>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
