import { lazy, type ComponentType } from 'react';

/** Reading the mail needs none of these: they are downloaded apart, so the list is on screen sooner. */
const PARTS = {
  accounts: () => import('../mailboxes/components/AccountsDialog'),
  awaited: () => import('../answers/components/AwaitedDialog'),
  calendars: () => import('../calendar/components/CalendarsDialog'),
  calendarView: () => import('../calendar/components/CalendarView'),
  composer: () => import('../writing/components/Composer'),
  eventFile: () => import('../calendar/components/EventFile'),
  eventFromMessage: () => import('../calendar/components/EventFromMessage'),
  openings: () => import('../writing/components/OpeningsDialog'),
  outbox: () => import('../writing/components/OutboxDialog'),
  settings: () => import('../settings/components/SettingsDialog'),
  subscriptions: () => import('../sorting/components/SubscriptionsDialog'),
};

/** How long after opening, if the browser never says it has nothing else to do. */
const AT_LATEST = 3000;

const backOnline = () => new Promise<void>((ok) => window.addEventListener('online', () => ok(), { once: true }));

/** Without a network it waits for it to come back. With one, the server has been updated and its files have new names: the page is loaded again. */
async function loadWithRetry<T>(load: () => Promise<T>): Promise<T> {
  try {
    return await load();
  } catch (e) {
    console.info('part of the page not loaded', e);
    if (navigator.onLine) window.location.reload();
    await backOnline();
    return loadWithRetry(load);
  }
}

const part = <P>(load: () => Promise<ComponentType<P>>) => lazy(async () => ({ default: await loadWithRetry(load) }));

export const AccountsDialog = part(async () => (await PARTS.accounts()).AccountsDialog);
export const AwaitedDialog = part(async () => (await PARTS.awaited()).AwaitedDialog);
export const CalendarsDialog = part(async () => (await PARTS.calendars()).CalendarsDialog);
export const CalendarView = part(async () => (await PARTS.calendarView()).CalendarView);
export const Composer = part(async () => (await PARTS.composer()).Composer);
export const EventFile = part(async () => (await PARTS.eventFile()).EventFile);
export const EventFromMessage = part(async () => (await PARTS.eventFromMessage()).EventFromMessage);
export const OpeningsDialog = part(async () => (await PARTS.openings()).OpeningsDialog);
export const OutboxDialog = part(async () => (await PARTS.outbox()).OutboxDialog);
export const SettingsDialog = part(async () => (await PARTS.settings()).SettingsDialog);
export const SubscriptionsDialog = part(async () => (await PARTS.subscriptions()).SubscriptionsDialog);

/** Once the mail is there, all the rest too: a click finds it ready, and an update of the server can't take it away from a page already open. */
export function fetchParts(): () => void {
  const fetchAll = () => void Promise.allSettled(Object.values(PARTS).map((load) => load()));
  if (!('requestIdleCallback' in window)) {
    const timer = globalThis.setTimeout(fetchAll, AT_LATEST);
    return () => globalThis.clearTimeout(timer);
  }
  const idle = window.requestIdleCallback(fetchAll, { timeout: AT_LATEST });
  return () => window.cancelIdleCallback(idle);
}
