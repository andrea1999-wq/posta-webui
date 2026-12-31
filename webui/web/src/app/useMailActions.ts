import { useQueryClient } from '@tanstack/react-query';
import { useCallback } from 'react';
import type {
  AccountView,
  Category,
  MessageAction,
  MessageRef,
  MessageSummary,
  SubscriptionSender,
  UndoInfo,
  Preferences,
} from '../../../shared/types';
import { api, type MailboxSel } from '../core/api';
import { FOLDER_LABEL } from '../list/components/Sidebar';
import { useFolders, useMessageAction, useTopics, useToasts } from '../core/hooks';
import { useRouter } from '../core/router';
import { categoryOf, listRoute, uniqueUse, viewKey, type Route } from '../core/routing';
import { updateSticky } from '../list/sticky';
import { removesFromList, swipeToAction, undoPlan, type Direction, type UndoStep } from '../list/swipe';
import { confirm } from '../core/dialogs';
import { outcome } from '../core/outcome';
import { num, tr } from '../core/language';
import { formatSnoozeTime } from '../list/snooze';
import { refKey, toRef } from '../core/util';
import type { useMailView } from './useMailView';
import type { Dispatch, SetStateAction } from 'react';

interface Ctx {
  route: Route;
  open: MessageRef | null;
  accountMap: Map<string, AccountView>;
  folders: ReturnType<typeof useFolders>;
  topics: ReturnType<typeof useTopics>;
  prefs: Preferences | undefined;
  inSnoozed: boolean;
  expand: ReturnType<typeof useMailView>['expand'];
  neighbour: ReturnType<typeof useMailView>['neighbour'];
  setSticky: ReturnType<typeof useMailView>['setSticky'];
  setChecked: Dispatch<SetStateAction<Set<string>>>;
  setOpenRef: (r: MessageRef | null) => void;
  back: ReturnType<typeof useRouter>['back'];
  push: ReturnType<typeof useToasts>['push'];
}

/** What is done to messages, each with its notice and the way to undo it. */
export function useMailActions({
  route,
  open,
  accountMap,
  folders,
  topics,
  prefs,
  inSnoozed,
  expand,
  neighbour,
  setSticky,
  setChecked,
  setOpenRef,
  back,
  push,
}: Ctx) {
  const qc = useQueryClient();
  const runAction = useMessageAction(useCallback((m: string) => push(m, true), [push]));

  const runUndo = useCallback(
    async (steps: UndoStep[]) => {
      for (const step of steps) await runAction(step.refs, step.action);
      push(tr`Annullato`);
    },
    [runAction, push],
  );

  const act = useCallback(
    async (picked: MessageRef[], action: MessageAction) => {
      const refs = expand(picked);
      // Snoozing again from the Snoozed folder only changes the time; the message stays.
      const removes = removesFromList(action) && !(action.type === 'snooze' && inSnoozed);
      if (removes && open && refs.some((r) => refKey(r) === refKey(open))) {
        const next = neighbour(open, 1);
        if (next && !refs.some((r) => refKey(r) === refKey(next))) setOpenRef(toRef(next));
        else back(listRoute(route));
      }
      if (removes) setChecked(new Set());
      if (route.unread) {
        const view = viewKey(route);
        setSticky((s) => ({
          view,
          keys: updateSticky(s.view === view ? s.keys : new Set(), refs.map(refKey), action),
        }));
      }
      const res = await runAction(refs, action);
      if (!res.ok) return;
      const n = picked.length;
      const conversations = refs.length > picked.length;
      const label =
        action.type === 'archive' || action.type === 'unsnooze'
          ? outcome(action.type, n, conversations)
          : action.type === 'delete'
            ? outcome(res.result?.permanent ? 'forever' : 'delete', n, conversations)
            : action.type === 'move'
              ? outcome('move', n, conversations, action.destination)
              : action.type === 'snooze'
                ? outcome('snooze', n, conversations, formatSnoozeTime(action.until))
                : null;
      for (const f of res.result?.createdFolders ?? []) push(tr`Ho creato la cartella "${f}".`);
      const undo = res.undo;
      if (label) push(label, false, undo ? { label: tr`Annulla§disfa`, run: () => void runUndo(undo) } : undefined);
      else if (undo && picked.length > 1)
        push(outcome('update', n, conversations), false, { label: tr`Annulla§disfa`, run: () => void runUndo(undo) });
      return undo;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [open, neighbour, expand, runAction, runUndo, route, back, push, inSnoozed],
  );

  /** Marks as read everything unread in a folder (or in every inbox), even if it isn't in the list. */
  const readAll = async (where: MailboxSel) => {
    // Asked twice, wherever it was touched: it can change tens of thousands of messages.
    const usage = where.accountId ? undefined : uniqueUse(where.folder);
    const id = where.accountId ? undefined : categoryOf(where.folder);
    const whereText = where.accountId
      ? accountMap.get(where.accountId)?.name
      : usage
        ? FOLDER_LABEL[usage]
        : id
          ? topics?.topics.find((t) => t.id === id)?.name
          : tr`Tutte le caselle`;
    if (!(await confirm(tr`Segnare tutto come letto?`, tr`Segna letti`, { text: whereText }))) return;
    if (
      !(await confirm(tr`Confermi di nuovo?`, tr`Sì, segna tutto`, {
        text: tr`Vale anche per le mail che non vedi nell'elenco. Se sono migliaia può volerci qualche minuto, e allora non si può annullare.`,
        danger: true,
      }))
    )
      return;
    push(tr`Segno tutto come letto: ti avviso quando ho finito`);
    try {
      const r = await api.readAll({ accountId: where.accountId, folder: where.folder });
      if (r.pending) return;
      const refs = r.marked.flatMap(({ uids, ...m }) => uids.map((uid) => ({ ...m, uid })));
      const steps: UndoStep[] = [];
      for (let i = 0; i < refs.length; i += 1000)
        steps.push({ refs: refs.slice(i, i + 1000), action: { type: 'seen', value: false } });
      for (const e of r.errors) push(`${accountMap.get(e.accountId)?.name ?? ''}: ${e.error}`, true);
      if (refs.length)
        push(
          refs.length === 1 ? tr`Un messaggio segnato letto` : tr`${refs.length} messaggi segnati letti`,
          false,
          { label: tr`Annulla§disfa`, run: () => void runUndo(steps) },
          12_000,
        );
      else if (!r.errors.length) push(tr`Non c'era niente da leggere`);
    } catch (err) {
      push((err as Error).message, true);
    }
    for (const queryKey of [['messages'], ['message'], ['folders']]) void qc.invalidateQueries({ queryKey });
  };

  /** All of a sender's list mail to the trash, in pieces. Even if it stops halfway, what has moved can be undone. */
  const trashSender = async (s: SubscriptionSender) => {
    const undo: UndoInfo[] = [];
    let moved = 0;
    const reread = () =>
      [['messages'], ['message'], ['folders'], ['subscriptions']].forEach(
        (queryKey) => void qc.invalidateQueries({ queryKey }),
      );
    try {
      for (;;) {
        const r = await api.trashSubscription(s.accountId, s.address);
        undo.push(...r.undo);
        moved += r.moved;
        if (!r.moved || !r.remaining) break;
      }
    } catch (err) {
      push((err as Error).message, true);
    }
    const steps = undoPlan({ type: 'delete' }, [], { undo, permanent: false, createdFolders: [] }, () => undefined);
    if (moved)
      push(
        moved === 1 ? tr`Una mail nel cestino` : tr`${num(moved)} mail nel cestino`,
        false,
        steps ? { label: tr`Annulla§disfa`, run: () => void runUndo(steps).then(reread) } : undefined,
        15_000,
      );
    reread();
  };

  /** Swipe actions: same as toolbar actions, with an undo toast for read/flag toggles too. */
  const swipeFor = (dir: Direction) => (dir === 'left' ? prefs?.swipeLeft : prefs?.swipeRight) ?? 'none';
  const isTrash = (m: MessageRef) =>
    folders.data?.find((f) => f.accountId === m.accountId)?.folders.find((f) => f.path === m.folder)?.specialUse ===
    'trash';
  /** From the trash deletion is forever: ask first. */
  const askDelete = async (refs: MessageRef[]) =>
    !refs.some(isTrash) ||
    confirm(
      refs.length === 1 ? tr`Eliminare per sempre?` : tr`Eliminare per sempre ${refs.length} messaggi?`,
      tr`Elimina`,
      { danger: true },
    );
  const actAsked = async (refs: MessageRef[], action: MessageAction) =>
    action.type !== 'delete' || (await askDelete(refs)) ? act(refs, action) : undefined;
  const onSwipe = async (m: MessageSummary, dir: Direction) => {
    const action = swipeToAction(swipeFor(dir), m);
    if (!action) return;
    const undo = await act([toRef(m)], action);
    if (!removesFromList(action) && undo) {
      const text =
        action.type === 'seen'
          ? action.value
            ? tr`Segnato letto`
            : tr`Segnato da leggere`
          : action.type === 'flagged'
            ? action.value
              ? tr`Contrassegnato`
              : tr`Contrassegno tolto`
            : tr`Fatto`;
      push(text, false, { label: tr`Annulla§disfa`, run: () => void runUndo(undo) });
    }
  };

  const setTopic = async (m: MessageRef, id: string | null, sender: boolean) => {
    try {
      const t = await api.setTopic([m], id, sender);
      qc.setQueryData(['folders', 'topics'], t);
      const name = t.topics.find((x) => x.id === id)?.name;
      push(name ? tr`Spostata nella categoria “${name}”.` : tr`Tolta dalle categorie.`);
      await qc.invalidateQueries({ queryKey: ['messages'] });
    } catch (err) {
      push((err as Error).message, true);
    }
  };

  const setCategory = async (address: string, category: Category | null) => {
    try {
      await api.setCategory(address, category);
      push(category ? tr`Fatto: vale anche per i prossimi messaggi.` : tr`Deciderò dal contenuto dei messaggi.`);
      await qc.invalidateQueries({ queryKey: ['messages'] });
    } catch (err) {
      push((err as Error).message, true);
    }
  };

  return { act, readAll, trashSender, swipeFor, askDelete, actAsked, onSwipe, setTopic, setCategory };
}
