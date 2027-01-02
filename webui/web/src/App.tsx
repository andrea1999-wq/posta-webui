import { useQueryClient } from '@tanstack/react-query';
import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { MessageRef, MessageSummary, Preferences } from '../../shared/types';
import { rowOf } from '../../shared/threads';
import { inboxUnread } from '../../shared/unread';
import { api, ApiError, EXPIRED, type MailboxSel } from './core/api';
import { writable } from './calendar/calendar';
import { openFile, useOpenedFile } from './calendar/openedFile';
import { forget } from './offline/store';
import { useCopy } from './offline/useCopy';
import { ConnectApp } from './sign-in/components/ConnectApp';
import { ConnectAssistant } from './sign-in/components/ConnectAssistant';
import type { ComposerInit } from './writing/components/Composer';
import { Invite } from './sign-in/components/Invitation';
import { Login } from './sign-in/components/Login';
import { waitingInvite } from './sign-in/invitation';
import { MessageList } from './list/components/MessageList';
import { paneOnly, useColumns } from './appearance/columns';
import { Separator } from './appearance/components/PaneDivider';
import { Reader } from './reading/components/Reader';
import { type Tab as SettingsTab } from './settings/components/sections';
import { ServerDown } from './core/components/ServerDown';
import { Sidebar } from './list/components/Sidebar';
import { ToastView } from './core/components/ToastView';
import {
  useAccounts,
  useCalendars,
  useFolders,
  useMe,
  useOutbox,
  usePrepared,
  useStarredUnread,
  useTheme,
  useToasts,
} from './core/hooks';
import { signatureBlock } from './signatures/choose';
import { useSignatures } from './signatures/useSignatures';
import { useRouter, type Location } from './core/router';
import { disablePush, setAppBadge } from './core/push';
import {
  CALENDAR,
  toOpen,
  HOME,
  listRoute,
  type UniqueUse,
  openMessageFolder,
  type Route,
  STARS,
} from './core/routing';
import { removesFromList, swipeToAction } from './list/swipe';
import { appVersion } from './core/devices';
import { waitingApp } from './sign-in/connectApp';
import { waitingAssistant } from './sign-in/connectAssistant';
import { missing } from './mailboxes/accountForm';
import { confirm } from './core/dialogs';
import { InstallHint } from './core/components/InstallHint';
import { IOS_TO_INSTALL } from './core/ios';
import { tr, applyLanguage } from './core/language';
import { formatFullDate, refKey, toRef } from './core/util';
import {
  AccountsDialog,
  AwaitedDialog,
  CalendarsDialog,
  CalendarView,
  Composer,
  EventFile,
  EventFromMessage,
  fetchParts,
  OpeningsDialog,
  OutboxDialog,
  SettingsDialog,
  SubscriptionsDialog,
} from './app/lazyParts';
import { useMailActions } from './app/useMailActions';
import { useMailView } from './app/useMailView';
import { useNotices } from './app/useNotices';
import { useShortcuts } from './app/useShortcuts';
import { useWriting } from './app/useWriting';

const closeFile = () => openFile(null);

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
  useCopy(loggedIn);
  usePrepared(loggedIn && accounts.length > 0);
  const starredUnread = useStarredUnread(loggedIn && accounts.length > 0);
  const { toasts, push, dismiss } = useToasts();

  useEffect(() => (loggedIn ? fetchParts() : undefined), [loggedIn]);

  // The server no longer recognises the session: check who we are again and the sign-in appears.
  useEffect(() => {
    if (!loggedIn) return;
    const on = () => void qc.invalidateQueries({ queryKey: ['me'] });
    window.addEventListener(EXPIRED, on);
    return () => window.removeEventListener(EXPIRED, on);
  }, [qc, loggedIn]);

  const [toConnect, setToConnect] = useState(() => waitingApp() !== null);
  const [assistant, setAssistant] = useState(() => waitingAssistant() !== null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [composer, setComposer] = useState<ComposerInit | null>(null);
  /** Bumped for every new composer, so it starts fresh even if the previous one looked alike. */
  const [composeId, setComposeId] = useState(0);
  const [lastOpenKey, setLastOpenKey] = useState<string | null>(null);
  /** The message to make an event out of. */
  const [eventFrom, setEventFrom] = useState<MessageRef | null>(null);
  const eventFile = useOpenedFile();
  const withCalendar = writable(useCalendars(!!me.data).data).length > 0;
  const [snoozeSignal, setSnoozeSignal] = useState(0);
  const composerDirty = useRef(false);
  // The chosen language follows the user on every device. Changing it reloads the page: not while writing.
  const language = me.data?.preferences.language;
  useEffect(() => {
    if (language !== undefined && !composer) applyLanguage(language);
  }, [language, composer]);
  const discardWriting = useRef(() => {});
  /** Entries pushed while the (non-modal) composer stayed open on top of them. */
  const composeNavs = useRef(0);

  // Browser Back/Forward: close the composer when leaving its entry; ignore stale overlay entries.
  const onPop = useCallback((prev: Location, next: Location) => {
    if (prev.state?.overlay === 'compose' && next.state?.overlay !== 'compose' && composerRef.current) {
      if (composerDirty.current) {
        // Stay: put the compose entry back, and leave it again only after a yes.
        router.current.reopen('compose');
        void confirm(tr`Buttare questo messaggio?`, tr`Butta via`, { danger: true }).then((yes) => {
          if (!yes || !composerRef.current) return;
          discardWriting.current();
          composerRef.current = null;
          setComposer(null);
          router.current.close('compose');
        });
        return;
      }
      discardWriting.current();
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
  const sel: MailboxSel = useMemo(
    () => ({ accountId: route.accountId, folder: route.folder }),
    [route.accountId, route.folder],
  );
  const query = route.q;
  /** What a mailbox calls its own sent, spam or trash folder. */
  const ownFolder = useCallback(
    (accountId: string, usage: UniqueUse) =>
      folders.data?.find((f) => f.accountId === accountId)?.folders.find((f) => f.specialUse === usage)?.path,
    [folders.data],
  );
  const openFolder = openMessageFolder(route, ownFolder);
  const open: MessageRef | null = useMemo(
    () =>
      route.open && openFolder
        ? {
            accountId: route.open.accountId,
            folder: openFolder,
            uid: route.open.uid,
            uidValidity: route.open.uidValidity,
          }
        : null,
    [route, openFolder],
  );
  const dialog =
    overlay === 'settings' ||
    overlay === 'accounts' ||
    overlay === 'outbox' ||
    overlay === 'calendars' ||
    overlay === 'subscriptions' ||
    overlay === 'openings' ||
    overlay === 'awaited'
      ? overlay
      : null;
  const columns = useColumns();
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

  const prefs = me.data?.preferences;
  const signatures = useSignatures(loggedIn);
  const signature = useCallback(
    (mailbox: string, kind: 'fresh' | 'reply') => signatureBlock(signatures.data, prefs?.signatureUse, mailbox, kind),
    [prefs, signatures.data],
  );
  const {
    effectiveSel,
    messagesQ,
    currentView,
    setSticky,
    listErrors,
    listPending,
    folderInfo,
    uniqueFolder,
    topics,
    category,
    theme: topic,
    isSentLike,
    inSnoozed,
    smart,
    setOpened,
    sections,
    rows,
    expand,
    folderTitle,
    title,
    rowIndex,
    neighbour,
  } = useMailView({ route, query, sel, accounts, accountMap, folders, loggedIn, open, prefs, ownFolder });

  // Smart mail: new mail in cards. What is opened from here stays in its card until
  // the view changes or refreshes, so the list doesn't jump while reading.

  const [invite, setInvite] = useState(waitingInvite);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('aspetto');
  const openSettings = useCallback(
    (tab: SettingsTab) => {
      setSettingsTab(tab);
      openOverlay('settings');
    },
    [openOverlay],
  );
  const { departing, removeAccount } = useNotices({
    loggedIn,
    accounts,
    accountMap,
    push,
    dismiss,
    go,
    openOverlay,
    openSettings,
  });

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
    document.title = !composer ? 'Posta' : appVersion(navigator.userAgent) ? 'Posta – scrivi' : tr`Posta – scrivi`;
  }, [composer]);

  // First run: open the account dialog.
  useEffect(() => {
    if (loggedIn && accountsQ.isSuccess && accounts.length === 0) openOverlay('accounts');
  }, [loggedIn, accountsQ.isSuccess, accounts.length, openOverlay]);

  /** Opening a message pushes an entry; switching to another one while open replaces it. */
  const openMessage = (m: MessageSummary) => {
    go({ ...route, open: toOpen(route, m) }, !!route.open);
  };
  const setOpenRef = (r: MessageRef | null) => go({ ...route, open: r ? toOpen(route, r) : null }, true);

  const { act, readAll, trashSender, swipeFor, askDelete, actAsked, onSwipe, setTopic, setCategory } = useMailActions({
    route,
    open,
    accountMap,
    folders,
    topics,
    prefs,
    inSnoozed,
    expand,
    neighbour,
    setSticky,
    setChecked,
    setOpenRef,
    back,
    push,
  });

  const {
    compose,
    composeMailto,
    showTracked,
    reply,
    halfDone,
    resume,
    halfDeleted,
    closeComposer,
    refreshMail,
    outboxAction,
    backToDraft,
    onSent,
  } = useWriting({
    me,
    loggedIn,
    accountsQ,
    accounts,
    accountMap,
    effectiveSel,
    signature,
    composer,
    setComposer,
    setComposeId,
    composerRef,
    composerDirty,
    discardWriting,
    composeNavs,
    overlay,
    openOverlay,
    closeOverlay,
    clearOverlay,
    go,
    ownFolder,
    departing,
    removeAccount,
    push,
  });

  /** Settings, at one of the boxes of the filters page. */
  const towardsSettings = (section: string) => {
    openSettings('filtri');
    window.setTimeout(() => document.getElementById(section)?.scrollIntoView({ block: 'start' }), 350);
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

  useShortcuts({
    off: !!(composer || dialog || route.calendar),
    open,
    rows,
    folders,
    rowIndex,
    neighbour,
    setOpenRef,
    openMessage,
    compose,
    setSnoozeSignal,
    act,
    actAsked,
    reply,
    setChecked,
    push,
  });

  if (me.isLoading) {
    return (
      <div className="center">
        <div className="spinner" />
      </div>
    );
  }
  if (me.error instanceof ApiError && me.error.status === 401)
    return invite ? <Invite code={invite} close={() => setInvite(null)} /> : <Login />;
  // Once open, a passing error doesn't take the page away: something may be half written.
  if (!me.data) return <ServerDown retry={() => void me.refetch()} />;
  if (invite) return <Invite code={invite} inside={me.data.name} close={() => setInvite(null)} />;

  if (toConnect) return <ConnectApp name={me.data!.name} close={() => setToConnect(false)} />;
  if (assistant) return <ConnectAssistant name={me.data!.name} close={() => setAssistant(false)} />;

  // Asked twice: it is one touch away from the settings, and getting back in takes the password.
  const logout = async () => {
    if (!(await confirm(tr`Uscire da Posta?`, tr`Esci`, { danger: true }))) return;
    if (
      !(await confirm(tr`Confermi di nuovo?`, tr`Sì, esci`, {
        text: tr`Su questo dispositivo non arriveranno più avvisi finché non rientri.`,
        danger: true,
      }))
    )
      return;
    // Stop this device's notifications along with the session.
    await disablePush().catch(() => {});
    setAppBadge(0);
    const { redirect } = await api.logout();
    await forget();
    qc.clear();
    window.location.href = redirect;
  };

  const savePreferences = (changes: Partial<Preferences>) => {
    const before = me.data!;
    const next = { ...before.preferences, ...changes };
    qc.setQueryData(['me'], { ...before, preferences: next });
    api.savePreferences(next).catch((e: Error) => {
      push(e.message, true);
      void qc.invalidateQueries({ queryKey: ['me'] });
    });
  };

  return (
    <div className="app" data-view={view} data-solo={paneOnly(columns, !!route.calendar, !!open)}>
      <Sidebar
        accounts={accounts}
        folders={folders.data}
        starredUnread={starredUnread}
        topics={topics}
        onTopics={() => towardsSettings('categorie')}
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
        onAwaited={() => openOverlay('awaited')}
        onAway={() => openSettings('risposte')}
        onReadAll={(s) => void readAll(s)}
        onCompose={compose}
        onAccounts={() => openOverlay('accounts')}
        onSettings={() => openSettings('aspetto')}
        accent={me.data!.preferences.accent}
        onAccent={(accent) => savePreferences({ accent })}
        outbox={{ count: outbox.data?.length ?? 0, failed: !!outbox.data?.some((i) => i.state === 'failed') }}
        onOutbox={() => openOverlay('outbox')}
        onLogout={() => void logout()}
        userLabel={me.data!.name || me.data!.email}
      />
      <Separator which="menu" />
      <div className="velo" aria-hidden="true" onClick={() => closeOverlay('nav')} />
      {route.calendar ? (
        <Suspense>
          <CalendarView
            onMenu={() => openOverlay('nav')}
            day={route.day}
            onManage={() => openOverlay('calendars')}
            onSettings={() => openSettings('calendario')}
            onToast={push}
          />
        </Suspense>
      ) : (
        <>
          <MessageList
            view={currentView}
            title={title}
            folderTitle={folderTitle}
            accountTitle={
              effectiveSel.accountId ? (accountMap.get(effectiveSel.accountId)?.name ?? '') : tr`Tutte le caselle`
            }
            onMenu={() => openOverlay('nav')}
            starredUnread={uniqueFolder === 'flagged' ? 0 : starredUnread}
            onStarred={() => go({ ...HOME, folder: STARS })}
            onStarRules={uniqueFolder === 'flagged' ? () => towardsSettings('regole-stelle') : undefined}
            onCalendar={() => go(CALENDAR)}
            smartPossible={effectiveSel.folder.toUpperCase() === 'INBOX'}
            smartOn={me.data!.preferences.smartInbox}
            onSmart={(smartInbox) => savePreferences({ smartInbox })}
            unread={
              uniqueFolder === 'flagged'
                ? starredUnread || undefined
                : category
                  ? topic?.unread
                  : isSentLike || uniqueFolder
                    ? undefined
                    : effectiveSel.accountId
                      ? (folderInfo?.unread ?? undefined)
                      : folders.data && inboxUnread(folders.data)
            }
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
          <Separator which="lista" />
          <Reader
            openRef={open}
            conversation={open ? rowOf(rows, open) : undefined}
            account={open ? accountMap.get(open.accountId) : undefined}
            multipleAccounts={accounts.length > 1}
            mine={accounts.map((a) => a.email)}
            folders={open ? folders.data?.find((f) => f.accountId === open.accountId) : undefined}
            isDrafts={
              !!open &&
              folders.data?.find((f) => f.accountId === open.accountId)?.folders.find((f) => f.path === open.folder)
                ?.specialUse === 'drafts'
            }
            theme={theme}
            markReadOnOpen={me.data!.preferences.markReadOnOpen}
            contactPhotos={me.data!.preferences.contactPhotos}
            onAction={(refs, a) => void actAsked(refs, a)}
            topics={topics?.on ? topics.topics : undefined}
            onTopic={(m, id, sender) => void setTopic(m, id, sender)}
            onCategory={smart ? (address, category) => void setCategory(address, category) : undefined}
            snoozeSignal={snoozeSignal}
            onEvent={withCalendar ? setEventFrom : undefined}
            onReply={reply}
            onMailto={(m) => void composeMailto(m, open?.accountId)}
            onBack={() => back(listRoute(route))}
            onGone={open ? onGone : () => {}}
          />
        </>
      )}
      <Suspense>{eventFile && <EventFile file={eventFile} onClose={closeFile} />}</Suspense>
      <Suspense>
        {eventFrom && (
          <EventFromMessage
            msgRef={eventFrom}
            onClose={(said) => {
              setEventFrom(null);
              if (said) push(said, false, { label: tr`Vedi`, run: () => go(CALENDAR) });
            }}
          />
        )}
      </Suspense>
      <Suspense>
        {composer && (
          <Composer
            key={composeId}
            init={composer}
            accounts={accounts}
            signature={signature}
            onClose={closeComposer}
            dirtyRef={composerDirty}
            discardRef={discardWriting}
            onToast={push}
            undoSeconds={me.data!.preferences.undoSendSeconds}
            askPixel={me.data!.preferences.askTracking}
            onChanged={refreshMail}
            onSent={onSent}
          />
        )}
      </Suspense>
      <Suspense>
        {dialog === 'accounts' && (
          <AccountsDialog
            accounts={accounts}
            defaults={me.data!.accountDefaults}
            signIns={me.data!.oauth}
            provider={me.data!.manager}
            onSetUp={() => {
              closeOverlay('accounts');
              openSettings('accessi');
            }}
            startWithNew={accounts.length === 0}
            onClose={() => closeOverlay('accounts')}
          />
        )}
        {dialog === 'calendars' && (
          <CalendarsDialog accounts={accounts} signIns={me.data!.oauth} onClose={() => closeOverlay('calendars')} />
        )}
        {dialog === 'settings' && (
          <SettingsDialog
            key={settingsTab}
            prefs={me.data!.preferences}
            hasPassword={me.data!.hasPassword}
            version={me.data!.version}
            provider={me.data!.manager}
            missingSignIns={missing(me.data!.oauth)}
            initialTab={settingsTab}
            onClose={() => closeOverlay('settings')}
          />
        )}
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
        {dialog === 'awaited' && (
          <AwaitedDialog accounts={accountMap} onGo={go} onClose={() => closeOverlay('awaited')} />
        )}
        {dialog === 'outbox' && (
          <OutboxDialog
            items={outbox.data ?? []}
            accounts={accountMap}
            onClose={() => closeOverlay('outbox')}
            onEdit={(i) => backToDraft(i.id, i.accountId, null)}
            onSendNow={(i) => outboxAction(() => api.sendNow(i.id))}
            onDiscard={async (i) => {
              const description = i.subject || tr`(senza oggetto)`;
              const safe = await (i.state === 'sent'
                ? confirm(
                    tr`“${description}” è già partito. Rinunciare alla copia in Inviati?`,
                    tr`Rinuncia alla copia`,
                  )
                : confirm(tr`Eliminare “${description}” senza inviarlo?`, tr`Elimina`, { danger: true }));
              if (safe)
                await outboxAction(async () => {
                  await api.discardSend(i.id);
                  removeAccount(i.id);
                });
            }}
          />
        )}
      </Suspense>
      {IOS_TO_INSTALL && !open && !route.calendar && !dialog && !composer && <InstallHint />}
      <div className="toast-stack" role="status" aria-live="polite">
        {halfDone && !composer && (
          <div className="toast">
            <span>
              {tr`Non avevi finito di scrivere “${halfDone.subject || halfDone.to || tr`senza oggetto`}” (${formatFullDate(halfDone.updatedAt)})`}
            </span>
            <button onClick={() => void resume(halfDone)}>{tr`Riprendi`}</button>
            <button onClick={() => void halfDeleted(halfDone)}>{tr`Elimina`}</button>
          </div>
        )}
        {toasts.map((t) => (
          <ToastView key={t.id} toast={t} onDismiss={dismiss} />
        ))}
      </div>
    </div>
  );
}
