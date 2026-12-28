import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';
import type { MessageDetail, MessageRef } from '../../../shared/types';
import { api } from '../core/api';
import { refKey } from '../core/util';
import { collect } from './collect';
import { useAway } from './connection';
import { lateMessages } from './messages';
import { trim } from './room';
import { useOffline, useOfflineMinutes } from './settings';

/** The copy on this device: keeps it up to date, and notices when the server goes away and comes back. */
export function useCopy(enabled: boolean): void {
  const qc = useQueryClient();
  const away = useAway();
  const on = useOffline();
  const minutes = useOfflineMinutes();
  useEffect(() => {
    if (!enabled || !on || away) return;
    // After the first lists, so as not to slow them down.
    const first = window.setTimeout(() => void collect(), 4_000);
    const every = window.setInterval(() => void collect(), minutes * 60_000);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(every);
    };
  }, [enabled, on, away, minutes]);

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
