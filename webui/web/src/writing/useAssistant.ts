import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import type { WritingHelpAsked, WritingHelpInput } from '../../../shared/types';
import { api } from '../core/api';

const EVERY = 2000;
/** A request to one's own assistant: left on the server, opened on the assistant's page, and followed until the text is back. */
export function useAssistant() {
  const [asked, setAsked] = useState<WritingHelpAsked | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const { data: help, error: lost } = useQuery({
    queryKey: ['writing-help', asked?.id],
    queryFn: () => api.writingHelp(asked!.id),
    enabled: !!asked,
    retry: false,
    refetchInterval: (q) => (q.state.data?.state === 'done' || q.state.error ? false : EVERY),
    // One is on the assistant's page meanwhile.
    refetchIntervalInBackground: true,
    gcTime: 0,
  });
  const last = useRef<string | null>(null);
  last.current = asked?.id ?? null;
  // Closed without waiting: the request doesn't stay there for an assistant to find.
  useEffect(() => () => void (last.current && api.dropWritingHelp(last.current).catch(() => {})), []);

  const ask = async (what: WritingHelpInput) => {
    // Opened now, while the browser still sees the click: after waiting for the server it would be blocked.
    const page = window.open('about:blank', '_blank');
    setBusy(true);
    setError('');
    try {
      const r = await api.askWritingHelp(what);
      if (page) {
        page.opener = null;
        page.location.replace(r.url);
      }
      setAsked(r);
    } catch (err) {
      page?.close();
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const again = () => {
    if (asked) void api.dropWritingHelp(asked.id).catch(() => {});
    setAsked(null);
  };
  return { asked: lost ? null : asked, help, busy, error: error || lost?.message || '', setError, ask, again };
}
