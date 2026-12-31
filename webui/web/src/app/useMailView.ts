import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { AccountView, MessageRef, MessageSummary, Preferences } from '../../../shared/types';
import { groupConversations, rowOf, type ConversationRow } from '../../../shared/threads';
import { mergePages } from '../../../shared/pages';
import { type MailboxSel } from '../core/api';
import { FOLDER_LABEL } from '../list/components/Sidebar';
import { useFolders, useMessages, useTopics } from '../core/hooks';
import { categoryOf, uniqueUse, type UniqueUse, viewKey, type Route } from '../core/routing';
import { withSticky } from '../list/sticky';
import { tr } from '../core/language';
import { smartSections } from '../list/smart';
import { refKey, toRef } from '../core/util';

interface Ctx {
  route: Route;
  query: string;
  sel: MailboxSel;
  accounts: AccountView[];
  accountMap: Map<string, AccountView>;
  folders: ReturnType<typeof useFolders>;
  loggedIn: boolean;
  open: MessageRef | null;
  prefs: Preferences | undefined;
  ownFolder: (accountId: string, usage: UniqueUse) => string | undefined;
}

/** What the list shows: the folder or the folders together, one row per conversation, with its title. */
export function useMailView({
  route,
  query,
  sel,
  accounts,
  accountMap,
  folders,
  loggedIn,
  open,
  prefs,
  ownFolder,
}: Ctx) {
  // With a single account the unified views are just that account's folders.
  const effectiveSel = useMemo<MailboxSel>(() => {
    if (sel.accountId !== null || accounts.length !== 1) return sel;
    const usage = uniqueUse(sel.folder);
    // Starred messages are in several folders even in one mailbox.
    if (usage === 'flagged' || categoryOf(sel.folder)) return sel;
    const folder = usage ? ownFolder(accounts[0]!.id, usage) : 'INBOX';
    return folder ? { accountId: accounts[0]!.id, folder } : sel;
  }, [sel, accounts, ownFolder]);
  const messagesQ = useMessages(effectiveSel, query, route.unread, loggedIn && accounts.length > 0);
  const serverMessages = useMemo(() => mergePages(messagesQ.data?.pages ?? []), [messagesQ.data]);

  // "Unread only": messages read in this view stay listed (dimmed) until the view changes or is
  // refreshed. Both the sticky keys and the last shown list are tied to the current view.
  const currentView = viewKey(route);
  const [sticky, setSticky] = useState<{ view: string; keys: Set<string> }>({ view: '', keys: new Set() });
  const lastShown = useRef<{ view: string; list: MessageSummary[] }>({ view: '', list: [] });
  const messages = useMemo(() => {
    if (!route.unread) return serverMessages;
    const keys = sticky.view === currentView ? sticky.keys : new Set<string>();
    const prev = lastShown.current.view === currentView ? lastShown.current.list : [];
    return withSticky(prev, serverMessages, keys, refKey);
  }, [serverMessages, sticky, currentView, route.unread]);
  useEffect(() => {
    lastShown.current = { view: currentView, list: messages };
  }, [currentView, messages]);
  const listErrors = messagesQ.data?.pages.at(-1)?.errors ?? [];
  const listPending = messagesQ.data?.pages.at(-1)?.pending ?? [];

  const currentFolders = effectiveSel.accountId
    ? folders.data?.find((f) => f.accountId === effectiveSel.accountId)
    : undefined;
  const folderInfo = currentFolders?.folders.find((f) => f.path === effectiveSel.folder);
  const uniqueFolder = effectiveSel.accountId === null ? uniqueUse(effectiveSel.folder) : undefined;
  const topics = useTopics(loggedIn && accounts.length > 0);
  const category = effectiveSel.accountId === null ? categoryOf(effectiveSel.folder) : undefined;
  const topic = category ? topics?.topics.find((t) => t.id === category) : undefined;
  const isSentLike =
    uniqueFolder === 'sent' ||
    uniqueFolder === 'drafts' ||
    folderInfo?.specialUse === 'sent' ||
    folderInfo?.specialUse === 'drafts';
  const inSnoozed = folderInfo?.specialUse === 'snoozed';
  const inDrafts = uniqueFolder === 'drafts' || folderInfo?.specialUse === 'drafts';

  // One row per conversation, Gmail-style, including your replies found in Sent.
  const related = useMemo(() => messagesQ.data?.pages.flatMap((p) => p.related ?? []) ?? [], [messagesQ.data]);
  const grouped = useMemo(
    () => groupConversations(messages, related, { group: !inDrafts }),
    [messages, related, inDrafts],
  );

  const smart = !!prefs?.smartInbox && !query && !route.unread && effectiveSel.folder.toUpperCase() === 'INBOX';
  const [opened, setOpened] = useState<{ view: string; keys: Set<string> }>({ view: '', keys: new Set() });
  useEffect(() => {
    if (!open) return;
    const k = refKey(open);
    setOpened((o) =>
      o.view !== currentView
        ? { view: currentView, keys: new Set([k]) }
        : o.keys.has(k)
          ? o
          : { ...o, keys: new Set(o.keys).add(k) },
    );
  }, [open, currentView]);
  const wasNew = useRef(new Set<string>());
  const sections = useMemo(() => {
    if (!smart) return null;
    // Only messages seen as unread stay in the card: opening one already read doesn't move it.
    for (const r of grouped) if (!r.seen) for (const m of r.members) wasNew.current.add(refKey(m));
    const kept = opened.view === currentView ? opened.keys : new Set<string>();
    return smartSections(grouped, (r) => r.members.some((m) => kept.has(refKey(m)) && wasNew.current.has(refKey(m))));
  }, [smart, grouped, opened, currentView]);
  const rows = useMemo<ConversationRow[]>(() => sections?.flatMap((x) => x.rows) ?? grouped, [sections, grouped]);
  /** Actions on a conversation apply to all of its messages in the listed folder. */
  const expand = useCallback(
    (refs: MessageRef[]) => {
      const out = new Map<string, MessageRef>();
      for (const r of refs) {
        const row = rowOf(rows, r);
        const list = row && row.members.some((m) => refKey(m) === refKey(r)) ? row.members.map(toRef) : [r];
        for (const m of list) out.set(refKey(m), m);
      }
      return [...out.values()];
    },
    [rows],
  );

  const folderTitle = effectiveSel.accountId
    ? ((folderInfo?.specialUse && FOLDER_LABEL[folderInfo.specialUse]) ??
      folderInfo?.name ??
      (effectiveSel.folder === 'INBOX' ? tr`Posta in arrivo` : effectiveSel.folder))
    : uniqueFolder
      ? FOLDER_LABEL[uniqueFolder]!
      : category
        ? (topic?.name ?? tr`Categoria`)
        : tr`Posta in arrivo`;
  const title = effectiveSel.accountId
    ? `${(folderInfo?.specialUse && FOLDER_LABEL[folderInfo.specialUse]) ?? folderInfo?.name ?? (effectiveSel.folder === 'INBOX' ? tr`Posta in arrivo` : effectiveSel.folder)}${accounts.length > 1 ? ` · ${accountMap.get(effectiveSel.accountId)?.name ?? ''}` : ''}`
    : uniqueFolder
      ? FOLDER_LABEL[uniqueFolder]!
      : category
        ? (topic?.name ?? tr`Categoria`)
        : tr`Tutte le caselle`;

  /** Move the selection to the neighbour of `ref`'s row (after archive/delete or j/k). */
  const rowIndex = useCallback(
    (ref: MessageRef) => {
      const row = rowOf(rows, ref);
      return row ? rows.indexOf(row) : -1;
    },
    [rows],
  );
  const neighbour = useCallback(
    (ref: MessageRef, dir: 1 | -1) => {
      const i = rowIndex(ref);
      return i === -1 ? null : (rows[i + dir] ?? rows[i - dir] ?? null);
    },
    [rows, rowIndex],
  );

  return {
    effectiveSel,
    messagesQ,
    currentView,
    setSticky,
    listErrors,
    listPending,
    folderInfo,
    uniqueFolder,
    topics,
    category,
    theme: topic,
    isSentLike,
    inSnoozed,
    smart,
    setOpened,
    sections,
    rows,
    expand,
    folderTitle,
    title,
    rowIndex,
    neighbour,
  };
}
