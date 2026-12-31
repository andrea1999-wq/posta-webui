import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { describe, expect, it } from 'vitest';

const source = fs.readFileSync(path.resolve(import.meta.dirname, '../public/sw.js'), 'utf8');

interface FakeNotification {
  title: string;
  tag?: string;
  data?: { join: string | null };
  silent?: boolean;
  actions?: { action: string; title: string }[];
  closed: boolean;
  close(): void;
}

/** Runs sw.js against a minimal fake service worker global and lets the test deliver pushes. */
function serviceWorker(/** Pages open now: whether each one can play a sound. */ pages: boolean[] = []) {
  const listeners = new Map<string, (event: unknown) => void>();
  const notifications: FakeNotification[] = [];
  const badges: (number | 'cleared')[] = [];
  const asked: string[] = [];
  /** Synchronous: a real one would keep the test waiting. */
  class MessageChannel {
    port1: { onmessage?: (e: { data: unknown }) => void } = {};
    port2 = { postMessage: (data: unknown) => this.port1.onmessage?.({ data }) };
  }
  const self = {
    location: { origin: 'https://mail.example.com' },
    addEventListener: (type: string, fn: (event: unknown) => void) => listeners.set(type, fn),
    registration: {
      showNotification: async (title: string, opts: Pick<FakeNotification, 'tag' | 'data' | 'actions' | 'silent'>) => {
        const n: FakeNotification = {
          title,
          tag: opts.tag,
          data: opts.data,
          actions: opts.actions,
          silent: opts.silent,
          closed: false,
          close: () => (n.closed = true),
        };
        notifications.push(n);
      },
      getNotifications: async () => notifications.filter((n) => !n.closed),
    },
    navigator: {
      language: 'it-IT',
      setAppBadge: async (n: number) => void badges.push(n),
      clearAppBadge: async () => void badges.push('cleared'),
    },
    clients: {
      claim: async () => {},
      matchAll: async () =>
        pages.map((yes) => ({
          postMessage: (m: { type: string; sound: string }, [port]: { postMessage: (x: boolean) => void }[]) => (
            asked.push(m.sound),
            port!.postMessage(yes)
          ),
        })),
    },
  };
  vm.runInNewContext(source, { self, URL, MessageChannel, setTimeout });
  const push = async (payload: unknown) => {
    let done: Promise<unknown> = Promise.resolve();
    listeners.get('push')!({ data: { json: () => payload }, waitUntil: (p: Promise<unknown>) => (done = p) });
    await done;
  };
  const open = () => notifications.filter((n) => !n.closed).map((n) => n.tag);
  return { push, open, badges, notifications, asked };
}

describe('service worker', () => {
  it('shows a notification for new mail and sets the app badge', async () => {
    const sw = serviceWorker();
    await sw.push({ title: 'Alice', body: 'Hi', tag: 'acc1:7', url: '/', badge: 3 });
    expect(sw.open()).toEqual(['acc1:7']);
    expect(sw.badges).toEqual([3]);
  });

  it('the sound of the mailbox is played by an open page, and then the notification keeps quiet', async () => {
    const mail = (sound?: string) => ({ title: 'Alice', tag: 'acc1:7', url: '/', sound });
    const heard = serviceWorker([false, true, true]);
    await heard.push(mail('bell'));
    expect([heard.asked, heard.notifications[0]!.silent]).toEqual([['bell', 'bell'], true]);
    const closed = serviceWorker();
    await closed.push(mail('bell'));
    await closed.push(mail());
    await closed.push(mail('none'));
    expect(closed.notifications.map((n) => n.silent)).toEqual([undefined, undefined, true]);
  });

  it('closes only the notifications named in a clear message, without showing anything', async () => {
    const sw = serviceWorker();
    await sw.push({ title: 'Alice', body: 'Hi', tag: 'acc1:7', url: '/' });
    await sw.push({ title: 'Bob', body: 'Yo', tag: 'acc1:8', url: '/' });
    await sw.push({ type: 'clear', tags: ['acc1:7', 'acc1:99'], badge: 1 });
    expect(sw.open()).toEqual(['acc1:8']);
    expect(sw.badges).toEqual([1]);
  });

  it('clears the app badge when a clear message says nothing is unread', async () => {
    const sw = serviceWorker();
    await sw.push({ type: 'clear', tags: ['acc1:7'], badge: 0 });
    expect(sw.badges).toEqual(['cleared']);
    expect(sw.open()).toEqual([]);
  });

  it('offers to join a meeting that is starting, only at a safe address', async () => {
    const sw = serviceWorker();
    await sw.push({ title: 'Call', tag: 'a', url: '/calendar', join: 'https://meet.example.com/x' });
    await sw.push({ title: 'Call', tag: 'b', url: '/calendar', join: 'javascript:alert(1)' });
    expect(sw.notifications.map((n) => n.data?.join)).toEqual(['https://meet.example.com/x', null]);
    expect(sw.notifications.map((n) => n.actions?.[0]?.title)).toEqual(['Partecipa', undefined]);
  });
});
