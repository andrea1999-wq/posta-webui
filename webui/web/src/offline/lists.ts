import type { ListResponse, MessageAction, MessageDetail, MessageRef, MessageSummary } from '../../../shared/types';
import type { MailboxSel } from '../core/api';
import { orCopy } from './connection';
import { pick, type Places, when } from './search';
import { canKeep, cutoff, updatedAt, markUpdated } from './settings';
import { dropMessages, readAll, keyOf, readOne, currentAge, write } from './store';

const PAGE = 100;
/** Cursor of a list made here: the server has never seen it. */
const HERE = 'offline:';
const isOfflineCursor = (cursor: string | null): cursor is string => !!cursor?.startsWith(HERE);
export const tooOld = (m: MessageSummary, day: number): boolean => when(m) < day;

/** The rows of a list just arrived from the server. */
export function rememberRows(r: ListResponse, startAge = currentAge(), inbox = false): Promise<unknown> | undefined {
  if (!canKeep() || r.stale || startAge !== currentAge()) return undefined;
  const day = cutoff();
  if (inbox) markUpdated();
  return write(
    startAge,
    'rows',
    [...r.messages, ...(r.related ?? [])].filter((m) => !tooOld(m, day)).map((m) => [keyOf(m), m]),
  );
}
/** An action the server carried out. */
export async function acted(refs: MessageRef[], action: MessageAction): Promise<void> {
  if (!canKeep()) return;
  const startAge = currentAge();
  if (action.type !== 'seen' && action.type !== 'flagged') return dropMessages(refs.map(keyOf));
  const rows = await Promise.all(refs.map((r) => readOne<MessageSummary>('rows', keyOf(r))));
  await write(
    startAge,
    'rows',
    rows.flatMap((m) => (m ? [[keyOf(m), { ...m, [action.type]: action.value }] as [string, unknown]] : [])),
  );
}

async function listOffline(
  sel: MailboxSel,
  cursor: string | null,
  q: string,
  unread: boolean,
): Promise<ListResponse | undefined> {
  // Never collected yet: an empty list would look like an empty mailbox.
  if (!updatedAt()) return undefined;
  // A page of the server's list can't go on from here: the list starts again from the copy (see App.tsx).
  if (cursor && !isOfflineCursor(cursor)) return { messages: [], related: [], cursor: null, errors: [], reset: false };
  const [rows, folders, accounts] = await Promise.all([
    readAll<MessageSummary>('rows'),
    readOne<Places['folders']>('answers', '/api/folders'),
    readOne<Places['accounts']>('answers', '/api/accounts'),
  ]);
  const { here, others } = await pick(
    rows,
    { folders: folders ?? [], accounts: accounts ?? [] },
    sel,
    q,
    unread,
    async (m) => (await readOne<MessageDetail>('bodies', keyOf(m)))?.text ?? '',
  );
  const from = cursor ? Number(cursor.slice(HERE.length)) : 0;
  return {
    messages: here.slice(from, from + PAGE),
    related: from ? [] : others,
    cursor: here.length > from + PAGE ? HERE + (from + PAGE) : null,
    errors: [],
    reset: false,
  };
}
export function list(
  sel: MailboxSel,
  cursor: string | null,
  q: string,
  unread: boolean,
  ask: () => Promise<ListResponse>,
): Promise<ListResponse> {
  if (isOfflineCursor(cursor))
    return listOffline(sel, cursor, q, unread).then(
      (l) => l ?? { messages: [], related: [], cursor: null, errors: [], reset: false },
    );
  const startAge = currentAge();
  const inbox = !cursor && !q && !unread && sel.folder === 'INBOX';
  // A search in every mailbox takes its time.
  return orCopy(
    async () => {
      const r = await ask();
      void rememberRows(r, startAge, inbox && !r.stale);
      return r;
    },
    () => listOffline(sel, cursor, q, unread),
    undefined,
    !!q,
  );
}
