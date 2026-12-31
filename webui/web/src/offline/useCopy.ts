import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';
import type { MessageDetail, MessageRef } from '../../../shared/types';
import { api } from '../core/api';
import { refKey } from '../core/util';
import { collect } from './collect';
import { useAway } from './connection';
import { lateMessages } from './messages';
import { trim } from './room';
import { canKeep, MINUTES } from './settings';

/** The copy on this device: keeps it up to date, and notices when the server goes away and comes back. */
export function useCopy(enabled: boolean): void {
  const qc = useQueryClient();
  const away = useAway();
  useEffect(() => {
    if (!enabled || !canKeep() || away) return;
    // Asks the browser not to empty it on its own when space runs out. Firefox would ask the user, and nobody has touched anything yet.
    if (!/firefox/i.test(navigator.userAgent)) void navigator.storage?.persist?.().catch(() => {});
    // After the first lists, so as not to slow them down.
    const first = window.setTimeout(() => void collect(), 4_000);
    const every = window.setInterval(() => void collect(), MINUTES * 60_000);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(every);
    };
  }, [enabled, away]);

  useEffect(() => {
    const late = (r: MessageRef, d: MessageDetail) => qc.setQueryData(['message', refKey(r), 'auto'], d);
    // The service worker has just kept an attachment.
    const file = (e: MessageEvent) => (e.data as { type?: string } | null)?.type === 'kept' && void trim();
    lateMessages.add(late);
    navigator.serviceWorker?.addEventListener('message', file);
    return () => {
      lateMessages.delete(late);
      navigator.serviceWorker?.removeEventListener('message', file);
    };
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
    const onVisible = () => document.visibilityState === 'visible' && knock();
    const every = window.setInterval(knock, 30_000);
    window.addEventListener('online', knock);
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      window.clearInterval(every);
      window.removeEventListener('online', knock);
      document.removeEventListener('visibilitychange', onVisible);
    };
  }, [away, qc]);
}
