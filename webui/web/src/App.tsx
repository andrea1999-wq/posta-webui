import { useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { MessageRef, MessageSummary, Preferences } from '../../shared/types';
import { rowOf } from '../../shared/threads';
import { inboxUnread } from '../../shared/unread';
import { api, ApiError, SCADUTA, type MailboxSel } from './core/api';
import { AwaitedDialog } from './answers/components/AwaitedDialog';
import { AccountsDialog } from './mailboxes/components/AccountsDialog';
import { CalendarsDialog } from './calendar/components/CalendarsDialog';
import { CalendarView } from './calendar/components/CalendarView';
import { EventFromMessage } from './calendar/components/EventFromMessage';
import { scrivibili } from './calendar/calendar';
import { forget } from './offline/store';
import { useCopy } from './offline/useCopy';
import { CollegaApp } from './sign-in/components/ConnectApp';
import { Composer, type ComposerInit } from './writing/components/Composer';
import { Invito } from './sign-in/components/Invitation';
import { Login } from './sign-in/components/Login';
import { invitoInAttesa } from './sign-in/invitation';
import { MessageList } from './list/components/MessageList';
import { OpeningsDialog } from './writing/components/OpeningsDialog';
import { soloUno, useColonne } from './appearance/columns';
import { Separatore } from './appearance/components/PaneDivider';
import { OutboxDialog } from './writing/components/OutboxDialog';
import { Reader } from './reading/components/Reader';
import { SettingsDialog } from './settings/components/SettingsDialog';
import { type Tab as SettingsTab } from './settings/components/sections';
import { ServerFermo } from './core/components/ServerDown';
import { Sidebar } from './list/components/Sidebar';
import { ToastView } from './core/components/ToastView';
import { SubscriptionsDialog } from './sorting/components/SubscriptionsDialog';
import { useAccounts, useCalendars, useFolders, useMe, useOutbox, usePronti, useStarredUnread, useTheme, useToasts } from './core/hooks';
import { signatureBlock } from './signatures/choose';
import { useSignatures } from './signatures/useSignatures';
import { useRouter, type Location } from './core/router';
import { disablePush, setAppBadge } from './core/push';
import { CALENDAR, daAprire, HOME, listRoute, type UsoUnica, openMessageFolder, type Route, STELLE } from './core/routing';
import { removesFromList, swipeToAction } from './list/swipe';
import { versioneApp } from './core/devices';
import { appInAttesa } from './sign-in/connectApp';
import { mancanti } from './mailboxes/accountForm';
import { conferma } from './core/dialogs';
import { InstallHint } from './core/components/InstallHint';
import { IOS_DA_INSTALLARE } from './core/ios';
import { tr, usaLingua } from './core/language';
import { formatFullDate, refKey, toRef } from './core/util';
import { useMailActions } from './app/useMailActions';
import { useMailView } from './app/useMailView';
import { useNotices } from './app/useNotices';
import { useShortcuts } from './app/useShortcuts';
import { useWriting } from './app/useWriting';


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
  usePronti(loggedIn && accounts.length > 0);
  const starredUnread = useStarredUnread(loggedIn && accounts.length > 0);
  const { toasts, push, dismiss } = useToasts();

  // The server no longer recognises the session: check who we are again and the sign-in appears.
  useEffect(() => {
    if (!loggedIn) return;
    const on = () => void qc.invalidateQueries({ queryKey: ['me'] });
    window.addEventListener(SCADUTA, on);
    return () => window.removeEventListener(SCADUTA, on);
  }, [qc, loggedIn]);

  const [daCollegare, setDaCollegare] = useState(() => appInAttesa() !== null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [composer, setComposer] = useState<ComposerInit | null>(null);
  /** Bumped for every new composer, so it starts fresh even if the previous one looked alike. */
  const [composeId, setComposeId] = useState(0);
  const [lastOpenKey, setLastOpenKey] = useState<string | null>(null);
  /** The message to make an event out of. */
  const [eventoDa, setEventoDa] = useState<MessageRef | null>(null);
  const conCalendario = scrivibili(useCalendars(!!me.data).data).length > 0;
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
  const dialog = overlay === 'settings' || overlay === 'accounts' || overlay === 'outbox' || overlay === 'calendars' || overlay === 'subscriptions' || overlay === 'openings' || overlay === 'awaited' ? overlay : null;
  const colonne = useColonne();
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
  const firma = useCallback((casella: string, kind: 'fresh' | 'reply') => signatureBlock(signatures.data, prefs?.signatureUse, casella, kind), [prefs, signatures.data]);
  const { effectiveSel, messagesQ, currentView, setSticky, listErrors, listPending, folderInfo, unica, topics, categoria, tema, isSentLike, inSnoozed, smart, setOpened, sections, rows, expand, folderTitle, title, rowIndex, neighbour } =
    useMailView({ route, query, sel, accounts, accountMap, folders, loggedIn, open, prefs, suaCartella });

  // Smart mail: new mail in cards. What is opened from here stays in its card until
  // the view changes or refreshes, so the list doesn't jump while reading.

  const [invito, setInvito] = useState(invitoInAttesa);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('aspetto');
  const openSettings = useCallback(
    (tab: SettingsTab) => {
      setSettingsTab(tab);
      openOverlay('settings');
    },
    [openOverlay],
  );
  const { inPartenza, viaConto } = useNotices({ loggedIn, accounts, accountMap, push, dismiss, go, openOverlay, openSettings });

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

  /** Opening a message pushes an entry; switching to another one while open replaces it. */
  const openMessage = (m: MessageSummary) => {
    go({ ...route, open: daAprire(route, m) }, !!route.open);
  };
  const setOpenRef = (r: MessageRef | null) => go({ ...route, open: r ? daAprire(route, r) : null }, true);

  const { act, readAll, trashSender, swipeFor, askDelete, actAsked, onSwipe, setTopic, setCategory } =
    useMailActions({ route, open, accountMap, folders, topics, prefs, inSnoozed, expand, neighbour, setSticky, setChecked, setOpenRef, back, push });

  const { compose, composeMailto, showTracked, reply, aMeta, riprendi, eliminaAMeta, closeComposer, refreshMail, outboxAction, backToDraft, onSent } =
    useWriting({ me, loggedIn, accountsQ, accounts, accountMap, effectiveSel, firma, composer, setComposer, setComposeId, composerRef, composerDirty, scartaScrittura, composeNavs, overlay, openOverlay, closeOverlay, clearOverlay, go, suaCartella, inPartenza, viaConto, push });

  /** Settings, at one of the boxes of the filters page. */
  const versoImpostazioni = (sezione: string) => {
    openSettings('filtri');
    window.setTimeout(() => document.getElementById(sezione)?.scrollIntoView({ block: 'start' }), 350);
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

  useShortcuts({ off: !!(composer || dialog || route.calendar), open, rows, folders, rowIndex, neighbour, setOpenRef, openMessage, compose, setSnoozeSignal, act, actAsked, reply, setChecked, push });

  if (me.isLoading) {
    return (
      <div className="center">
        <div className="spinner" />
      </div>
    );
  }
  if (me.error instanceof ApiError && me.error.status === 401) return invito ? <Invito codice={invito} chiudi={() => setInvito(null)} /> : <Login />;
  // Once open, a passing error doesn't take the page away: something may be half written.
  if (!me.data) return <ServerFermo riprova={() => void me.refetch()} />;
  if (invito) return <Invito codice={invito} dentro={me.data.name} chiudi={() => setInvito(null)} />;

  if (daCollegare) return <CollegaApp nome={me.data!.name} chiudi={() => setDaCollegare(false)} />;

  const logout = async () => {
    // Stop this device's notifications along with the session.
    await disablePush().catch(() => {});
    setAppBadge(0);
    const { redirect } = await api.logout();
    await forget();
    qc.clear();
    window.location.href = redirect;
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
    <div className="app" data-view={view} data-solo={soloUno(colonne, !!route.calendar, !!open)}>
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
        onAwaited={() => openOverlay('awaited')}
        onAway={() => openSettings('risposte')}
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
        <CalendarView onMenu={() => openOverlay('nav')} day={route.day} onManage={() => openOverlay('calendars')} onSettings={() => openSettings('calendario')} onToast={push} />
      ) : (
        <>
          <MessageList
            vista={currentView}
            title={title}
            folderTitle={folderTitle}
            accountTitle={effectiveSel.accountId ? (accountMap.get(effectiveSel.accountId)?.name ?? '') : tr`Tutte le caselle`}
            onMenu={() => openOverlay('nav')}
            starredUnread={unica === 'flagged' ? 0 : starredUnread}
            onStarred={() => go({ ...HOME, folder: STELLE })}
            onStarRules={unica === 'flagged' ? () => versoImpostazioni('regole-stelle') : undefined}
            onCalendar={() => go(CALENDAR)}
            smartPossible={effectiveSel.folder.toUpperCase() === 'INBOX'}
            smartOn={me.data!.preferences.smartInbox}
            onSmart={(smartInbox) => salvaPreferenze({ smartInbox })}
            unread={unica === 'flagged' ? starredUnread || undefined : categoria ? tema?.unread : isSentLike || unica ? undefined : effectiveSel.accountId ? (folderInfo?.unread ?? undefined) : folders.data && inboxUnread(folders.data)}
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
            miei={accounts.map((a) => a.email)}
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
            onEvento={conCalendario ? setEventoDa : undefined}
            onReply={reply}
            onMailto={(m) => void composeMailto(m, open?.accountId)}
            onBack={() => back(listRoute(route))}
            onGone={open ? onGone : () => {}}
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
          chiediPixel={me.data!.preferences.askTracking}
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
      {dialog === 'awaited' && <AwaitedDialog accounts={accountMap} onGo={go} onClose={() => closeOverlay('awaited')} />}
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
      {IOS_DA_INSTALLARE && !open && !route.calendar && !dialog && !composer && <InstallHint />}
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
          <ToastView key={t.id} toast={t} onDismiss={dismiss} />
        ))}
      </div>
    </div>
  );
}
