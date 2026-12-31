import type { AccountView } from '../../../shared/types';
import { useCallback, useEffect, useRef } from 'react';
import { type Tab as SettingsTab } from '../settings/components/sections';
import {
  useLiveUpdates,
  useToasts,
  type OutboxEvent,
  type ReadAllEvent,
  type ReminderEvent,
  type SnoozeEndedEvent,
} from '../core/hooks';
import { takeMailtoParam } from '../writing/mailto';
import { useRouter } from '../core/router';
import { notificationTarget, registerServiceWorker, syncPush } from '../core/push';
import { HOME, parseLocation, toAwaited, settingsSection, towardsOutbox, type Route } from '../core/routing';
import { tr } from '../core/language';
import { isSound, playSound } from '../core/sounds';

interface Ctx {
  loggedIn: boolean;
  accounts: AccountView[];
  accountMap: Map<string, AccountView>;
  push: ReturnType<typeof useToasts>['push'];
  dismiss: ReturnType<typeof useToasts>['dismiss'];
  go: (r: Route, replace?: boolean) => void;
  openOverlay: ReturnType<typeof useRouter>['openOverlay'];
  openSettings: (tab: SettingsTab) => void;
}

/** What arrives by itself: snoozed messages coming back, messages that leave, taps on a notification. */
export function useNotices({ loggedIn, accounts, accountMap, push, dismiss, go, openOverlay, openSettings }: Ctx) {
  // A snoozed message is back: say so while the app is open (phones get a notification instead).
  const onSnoozeEnded = useCallback(
    (ev: SnoozeEndedEvent) => {
      const text = tr`È tornato: ${`${ev.subject || tr`(senza oggetto)`}${ev.from ? ` (${ev.from})` : ''}`}`;
      const target =
        ev.uid && ev.uidValidity ? { accountId: ev.accountId, uidValidity: ev.uidValidity, uid: ev.uid } : null;
      push(text, false, target ? { label: tr`Apri`, run: () => go({ ...HOME, open: target }) } : undefined);
    },
    [push, go],
  );
  /** Messages sent from this page still waiting, with their notice: for these we tell when they really leave. */
  const departing = useRef(new Map<string, number>());
  const removeAccount = useCallback(
    (id: string) => {
      const notice = departing.current.get(id);
      if (notice !== undefined) dismiss(notice);
      return departing.current.delete(id);
    },
    [dismiss],
  );
  const onOutboxEvent = useCallback(
    (ev: OutboxEvent) => {
      if (ev.assistant)
        push(
          tr`“${ev.assistant}” sta per spedire un messaggio: parte fra un minuto.`,
          false,
          { label: tr`Vedi`, run: () => openOverlay('outbox') },
          30_000,
        );
      else if (ev.failed) {
        removeAccount(ev.failed);
        push(
          tr`Messaggio non inviato: ${ev.error ?? tr`errore`}`,
          true,
          { label: tr`Vedi`, run: () => openOverlay('outbox') },
          12_000,
        );
      } else if (ev.sent) {
        const own = removeAccount(ev.sent);
        if (ev.warning) push(tr`Inviato. ${ev.warning}`, true);
        else if (own) push(tr`Inviato`);
      }
    },
    [push, openOverlay, removeAccount],
  );
  const onReadAllEvent = useCallback(
    (ev: ReadAllEvent) => {
      for (const e of ev.errors) push(`${accountMap.get(e.accountId)?.name ?? ''}: ${e.error}`, true);
      if (ev.marked) push(ev.marked === 1 ? tr`Un messaggio segnato letto` : tr`${ev.marked} messaggi segnati letti`);
    },
    [push, accountMap],
  );
  const onReminder = useCallback(
    (ev: ReminderEvent) => {
      const { join } = ev;
      const run = () =>
        join
          ? void window.open(join, '_blank', 'noopener')
          : go(parseLocation('/calendar', new URL(ev.url, window.location.origin).search));
      push(
        [ev.title, ev.body].filter(Boolean).join(': '),
        false,
        { label: join ? tr`Partecipa` : tr`Vedi`, run },
        30_000,
      );
    },
    [push, go],
  );
  const onUnanswered = useCallback(
    () =>
      push(
        tr`Un tuo messaggio non ha ancora avuto risposta.`,
        false,
        { label: tr`Vedi`, run: () => openOverlay('awaited') },
        12_000,
      ),
    [push, openOverlay],
  );
  useLiveUpdates(loggedIn, onSnoozeEnded, onOutboxEvent, onReadAllEvent, onReminder, onUnanswered);

  // Opened from a security alert when the page wasn't there yet.
  useEffect(() => {
    const section = settingsSection(window.location.search);
    if (!loggedIn || !section) return;
    window.history.replaceState(window.history.state, '', '/');
    openSettings(section);
  }, [loggedIn, openSettings]);
  // Opened from the alert of an assistant about to send, or of a message nobody has answered.
  useEffect(() => {
    const which = towardsOutbox(window.location.search)
      ? 'outbox'
      : toAwaited(window.location.search)
        ? 'awaited'
        : null;
    if (!loggedIn || !which) return;
    window.history.replaceState(window.history.state, '', '/');
    openOverlay(which);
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
      const section = settingsSection(u.search);
      if (section) openSettings(section);
      else if (towardsOutbox(u.search)) openOverlay('outbox');
      else if (toAwaited(u.search)) openOverlay('awaited');
      else go(parseLocation(u.pathname, u.search));
      return true;
    };
    // From the PC and Android apps: if nobody answers (page not ready) they load the address themselves.
    const fromApp = (e: Event) => open((e as CustomEvent).detail) && e.preventDefault();
    const onMessage = (e: MessageEvent) => {
      const data = e.data as { type?: string; url?: unknown; sound?: unknown } | null;
      if (data?.type === 'open') open(data.url);
      // New mail with a sound of its own: the service worker can't play it, and wants to know whether it was heard.
      if (data?.type === 'sound' && isSound(data.sound))
        void playSound(data.sound).then((yes) => e.ports[0]?.postMessage(yes));
    };
    window.addEventListener('posta-apri', fromApp);
    navigator.serviceWorker?.addEventListener('message', onMessage);
    return () => {
      window.removeEventListener('posta-apri', fromApp);
      navigator.serviceWorker?.removeEventListener('message', onMessage);
    };
  }, [loggedIn, go, openSettings]);

  return { departing, removeAccount };
}
