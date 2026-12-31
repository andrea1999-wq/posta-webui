import { useQueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import type { MessageAction, MessageDetail, MessageRef, MessageSummary } from '../../../shared/types';
import { rowOf, type ConversationRow } from '../../../shared/threads';
import { quotableDetail, replyTarget, type ReplyKind } from '../reading/components/Reader';
import { useFolders, useToasts } from '../core/hooks';
import { spamAction } from '../sorting/spam';
import { refKey, toRef } from '../core/util';
import type { useMailView } from './useMailView';
import type { Dispatch, SetStateAction } from 'react';

interface Ctx {
  off: boolean;
  open: MessageRef | null;
  rows: ConversationRow[];
  folders: ReturnType<typeof useFolders>;
  rowIndex: ReturnType<typeof useMailView>['rowIndex'];
  neighbour: ReturnType<typeof useMailView>['neighbour'];
  setOpenRef: (r: MessageRef | null) => void;
  openMessage: (m: MessageSummary) => void;
  compose: () => void;
  setSnoozeSignal: Dispatch<SetStateAction<number>>;
  act: (refs: MessageRef[], action: MessageAction) => Promise<unknown>;
  actAsked: (refs: MessageRef[], action: MessageAction) => Promise<unknown>;
  reply: (kind: ReplyKind, d: MessageDetail) => void;
  setChecked: Dispatch<SetStateAction<Set<string>>>;
  push: ReturnType<typeof useToasts>['push'];
}

/** Keyboard shortcuts (ignored while typing). */
export function useShortcuts({
  off,
  open,
  rows,
  folders,
  rowIndex,
  neighbour,
  setOpenRef,
  openMessage,
  compose,
  setSnoozeSignal,
  act,
  actAsked,
  reply,
  setChecked,
  push,
}: Ctx) {
  const qc = useQueryClient();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (off || e.metaKey || e.ctrlKey || e.altKey) return;
      if (t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName)) return;
      const cur = open ? rowOf(rows, open) : undefined;
      switch (e.key) {
        case 'j':
        case 'k': {
          const next = open ? neighbour(open, e.key === 'j' ? 1 : -1) : rows[0];
          if (next && (!open || next !== cur)) {
            const idx = rows.indexOf(next);
            const curIdx = open ? rowIndex(open) : -1;
            if (!open || (e.key === 'j' ? idx > curIdx : idx < curIdx)) {
              if (open) setOpenRef(toRef(next));
              else openMessage(next);
            }
          }
          break;
        }
        case 'c':
          compose();
          break;
        case 'e':
          if (open) void act([open], { type: 'archive' });
          break;
        case 'b':
          if (open) setSnoozeSignal((n) => n + 1);
          break;
        case '#':
        case 'Delete':
          if (open) void actAsked([open], { type: 'delete' });
          break;
        case '!': {
          const spam =
            open &&
            spamAction(
              folders.data?.find((f) => f.accountId === open.accountId),
              open.folder,
            );
          if (open && spam) void act([open], spam.action);
          break;
        }
        case 's':
          if (open && cur) void act([open], { type: 'flagged', value: !cur.flagged });
          break;
        case 'u':
          if (open) void act([open], { type: 'seen', value: false });
          break;
        case 'r':
        case 'a':
        case 'f': {
          if (!open) break;
          const d = qc.getQueryData<MessageDetail>(['message', refKey(replyTarget(cur, open)), 'auto']);
          const kind = e.key === 'r' ? 'reply' : e.key === 'a' ? 'replyAll' : 'forward';
          if (d)
            void quotableDetail(qc, d).then(
              (quoted) => reply(kind, quoted),
              (err: Error) => push(err.message, true),
            );
          break;
        }
        case 'Escape':
          setChecked(new Set());
          break;
        default:
          return;
      }
      e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });
}
