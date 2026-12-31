import { useQueries, useQueryClient } from '@tanstack/react-query';
import type { AttachmentView, MessageRef } from '../../../../shared/types';
import { writable } from '../calendar';
import { destination, isIcs } from '../invites';
import { api } from '../../core/api';
import { useCalendars, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { refKey } from '../../core/util';
import { downloadFile } from '../../reading/download';
import { InviteCard } from './InviteCard';

/** Of a message: beyond this many files they are only downloaded. */
const MAX_FILE = 5;

/** The appointments attached to a message, ready to go in the calendar. The same one attached twice shows once. */
export function Invites({ msgRef, list }: { msgRef: MessageRef; list: AttachmentView[] }) {
  const qc = useQueryClient();
  const file = list.filter(isIcs).slice(0, MAX_FILE);
  const me = useMe().data;
  const calendars = writable(useCalendars(file.length > 0).data);
  const key = (x: AttachmentView, saved: boolean) => ['invite', refKey(msgRef), x.part ?? x.index, saved];
  const ask = (saved: boolean) =>
    file.map((x) => ({
      queryKey: key(x, saved),
      queryFn: () => api.invite(msgRef, x, saved),
      staleTime: saved ? 60_000 : Infinity,
      retry: false,
      enabled: !saved || calendars.length > 0,
    }));
  const cached = useQueries({ queries: ask(false) });
  const searched = useQueries({ queries: ask(true) });
  const shown = new Set<string>();
  return (
    <>
      {file.map((x, i) => {
        const invite = searched[i]?.data ?? cached[i]?.data;
        if (!invite) return null;
        const signature = invite.events.map((e) => `${e.uid} ${e.start}`).join('\n');
        if (shown.has(signature)) return null;
        shown.add(signature);
        return (
          <InviteCard
            key={x.index}
            invite={invite}
            search={searched[i]?.isFetching ?? false}
            calendars={calendars}
            choice={destination(me?.preferences, calendars)}
            onAccept={async (id) => {
              const r = await api.acceptInvite(msgRef, x, id);
              void qc.invalidateQueries({ queryKey: ['events'] });
              void qc.invalidateQueries({ queryKey: ['invite'], predicate: (q) => q.queryKey.at(-1) === true });
              return r;
            }}
            onAnswer={async (r, id) => {
              const outcome = await api.answerInvite(msgRef, x, r, id);
              void qc.invalidateQueries({ queryKey: ['events'] });
              void qc.invalidateQueries({ queryKey: ['invite'] });
              return outcome;
            }}
            onApp={() => downloaded(api.attachmentUrl(msgRef, x), x.filename)}
            onRemember={(inviteTarget) => {
              const current = qc.getQueryData<typeof me>(['me']);
              if (!current) return;
              const preferences = { ...current.preferences, inviteTarget };
              qc.setQueryData(['me'], { ...current, preferences });
              api.savePreferences(preferences).catch(() => qc.invalidateQueries({ queryKey: ['me'] }));
            }}
          />
        );
      })}
    </>
  );
}

async function downloaded(url: string, name: string) {
  let error: string | null = null;
  await downloadFile(
    url,
    name.toLowerCase().endsWith('.ics') ? name : `${name}.ics`,
    (s) => (error = s.status === 'error' ? s.message : null),
  );
  if (error) throw new Error(error);
}
