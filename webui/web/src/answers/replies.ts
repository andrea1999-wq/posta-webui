import { useQuery, useQueryClient } from '@tanstack/react-query';
import type { ReadyReply, ReadyReplyInput } from '../../../shared/types';
import { api } from '../core/api';
import { tr } from '../core/language';
import { mark, OFFICE_FIELDS } from '../signatures/office';

/** What can go in a ready-made reply, and what stands for it in the text: who it goes to and its subject, then the details of who writes. */
export const REPLY_FIELDS: [string, string][] = [
  [tr`Destinatario§campo`, mark(tr`destinatario§campo`)],
  [tr`Oggetto`, mark(tr`oggetto§campo`)],
  [tr`Data di oggi`, mark(tr`oggi§campo`)],
  [tr`Il mio nome`, mark(tr`nome`)],
  ...OFFICE_FIELDS.slice(1).map(([, label, name]): [string, string] => [label, mark(name)]),
  [tr`Email`, mark('email')],
];
export const NEW_REPLY: ReadyReplyInput = { name: '', html: '<div><br></div>' };

/** One's own and those shared, while writing and in the settings. */
export const useReplies = (enabled = true) =>
  useQuery({ queryKey: ['replies'], queryFn: api.replies, enabled, staleTime: 5 * 60_000 });
/** For whoever manages the server: the shared ones, with whom they are for. */
export const useSharedReplies = () => useQuery({ queryKey: ['office-replies'], queryFn: api.sharedReplies });
export function useReplyChanges(shared: boolean) {
  const qc = useQueryClient();
  const refreshReplies = () =>
    Promise.all([['replies'], ['office-replies']].map((queryKey) => qc.invalidateQueries({ queryKey })));
  return {
    save: async (r: ReadyReply | ReadyReplyInput) => {
      await api.saveReply(r, shared);
      await refreshReplies();
    },
    remove: async (id: string) => {
      await api.removeReply(id, shared);
      await refreshReplies();
    },
  };
}
