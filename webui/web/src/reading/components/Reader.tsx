import { useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { ArrowLeft, Mail, PenSquare, Reply, ReplyAll } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { ConversationRow } from '../../../../shared/threads';
import type {
  AccountFolders,
  AccountView,
  Category,
  DomainName,
  MessageAction,
  MessageDetail,
  MessageRef,
  Topic,
  MessageSummary,
} from '../../../../shared/types';
import { api, ApiError } from '../../core/api';
import type { ResolvedTheme } from '../../core/hooks';
import { refKey, toRef } from '../../core/util';
import { MessageMenu, type Commands } from './MessageMenu';
import { QuickButton } from './QuickButton';
import { useColumns } from '../../appearance/columns';
import { ColumnsButton } from '../../appearance/components/ColumnsButton';
import { spamAction } from '../../sorting/spam';
import { toEveryone } from '../../writing/replies';
import { withPhotos } from '../../writing/inlineImages';
import { tr } from '../../core/language';
import { forgetOldMessages } from '../keep';
import { OWN, MessageCard } from './MessageCard';
import { ENOUGH, Summary } from './Summary';

/** After this long, a message that is still loading says so (it gives up at MESSAGE_TIMEOUT_MS). */
export const SLOW_LOAD_MS = 8_000;

/** True once `active` has been true for `ms` without a break. */
export function useTakingLong(active: boolean, ms: number): boolean {
  const [long, setLong] = useState(false);
  useEffect(() => {
    setLong(false);
    if (!active) return;
    const t = setTimeout(() => setLong(true), ms);
    return () => clearTimeout(t);
  }, [active, ms]);
  return active && long;
}

export type ReplyKind = 'reply' | 'replyAll' | 'forward' | 'editDraft';

/**
 * The message to quote in a reply or a forward: the one already here, as it's on screen. The server isn't asked again;
 * its pictures are inside it, and what was blocked has no address left. Only those of a large message may still be missing.
 */
export async function quotableDetail(qc: QueryClient, d: MessageDetail): Promise<MessageDetail> {
  const shown = (['pixel', 'load'] as const)
    .map((how) => qc.getQueryData<MessageDetail>(['message', refKey(d), how]))
    .find(Boolean);
  return withPhotos(qc, shown ?? d);
}

/** The message a reply goes to, like Gmail: the newest one of the conversation. */
export function replyTarget(conversation: ConversationRow | undefined, openRef: MessageRef): MessageRef {
  const last = conversation?.thread.at(-1);
  return last ? toRef(last) : openRef;
}

interface Props {
  openRef: MessageRef | null;
  /** The list row of the open message: its whole conversation. Absent e.g. for a deep link. */
  conversation?: ConversationRow;
  account: AccountView | undefined;
  /** The user has more than one account, so which one received the message is worth showing. */
  multipleAccounts: boolean;
  /** The addresses of all our mailboxes: they don't count as someone to reply to. */
  mine: string[];
  folders: AccountFolders | undefined;
  isDrafts: boolean;
  theme: ResolvedTheme;
  markReadOnOpen: boolean;
  /** Show senders' pictures instead of only their initials. */
  contactPhotos: boolean;
  onAction: (refs: MessageRef[], action: MessageAction) => void;
  /** Opens the snooze menu whenever it changes (keyboard shortcut). */
  snoozeSignal: number;
  onReply: (kind: ReplyKind, detail: MessageDetail) => void;
  /** Present when the sender's group can be corrected (smart mail). */
  onCategory?: (address: string, category: Category | null) => void;
  /** Categories, when they are on, and how to correct one. */
  topics?: Topic[];
  onTopic?: (m: MessageRef, id: string | null, sender: boolean) => void;
  /** Makes an event out of a message; absent without a calendar to write in. */
  onEvent?: (m: MessageRef) => void;
  /** A mailto: link in a plain-text body was clicked. */
  onMailto: (mailto: string) => void;
  onBack: () => void;
  /** The message is gone (404) or its folder's UIDVALIDITY changed (stale). */
  onGone: (stale: boolean) => void;
}

export const retry = (n: number, err: Error) => !(err instanceof ApiError && err.status < 500) && n < 1;

export function Reader({
  openRef,
  conversation,
  account,
  multipleAccounts,
  mine,
  folders,
  isDrafts,
  theme,
  markReadOnOpen,
  contactPhotos,
  onAction,
  snoozeSignal,
  onReply,
  topics,
  onTopic,
  onCategory,
  onMailto,
  onEvent,
  onBack,
  onGone,
}: Props) {
  const key = openRef ? refKey(openRef) : '';
  const two = useColumns() === 'due';
  const [busy, setBusy] = useState(false);
  /** On phones the subject is next to "Back", on two lines at most until it is touched. */
  const [entire, setEntire] = useState('');
  const [localError, setLocalError] = useState<string | null>(null);
  /** Messages the user expanded or collapsed by hand. */
  const [toggled, setToggled] = useState<Map<string, boolean>>(new Map());
  useEffect(() => {
    setLocalError(null);
    setToggled(new Map());
  }, [key]);

  // The conversation, oldest first. The open message is in it; without a list row it's alone.
  const items: { ref: MessageRef; summary?: MessageSummary }[] = useMemo(() => {
    if (!openRef) return [];
    if (conversation?.thread.some((m) => refKey(m) === key))
      return conversation.thread.map((m) => ({ ref: toRef(m), summary: m }));
    return [{ ref: openRef }];
  }, [openRef, conversation, key]);
  const primary = openRef ? replyTarget(items.length > 1 ? conversation : undefined, openRef) : null;
  const primaryKey = primary ? refKey(primary) : '';

  // Expanded by default: the newest message and the ones that were unread when the conversation
  // was opened (they stay expanded once read).
  const unreadAtOpen = useRef({ key: '', keys: new Set<string>() });
  if (unreadAtOpen.current.key !== key) unreadAtOpen.current = { key, keys: new Set() };
  for (const it of items) if (it.summary && !it.summary.seen) unreadAtOpen.current.keys.add(refKey(it.ref));
  const isExpanded = (k: string) =>
    toggled.get(k) ?? (items.length === 1 || k === primaryKey || unreadAtOpen.current.keys.has(k));
  const toggle = (k: string) => setToggled((t) => new Map(t).set(k, !isExpanded(k)));

  const qc = useQueryClient();
  useEffect(() => forgetOldMessages(qc), [qc, key]);
  // The newest message: what the toolbar replies to (shared with its card's query).
  const q = useQuery({
    queryKey: ['message', primaryKey, 'auto'],
    queryFn: () => api.message(primary!, 'auto'),
    enabled: !!primary,
    staleTime: 5 * 60_000,
    retry,
  });
  const d = q.data;

  // Mark the conversation read when opened (once per opening).
  const marked = useRef('');
  useEffect(() => {
    if (!openRef) marked.current = '';
    if (!markReadOnOpen || !openRef || marked.current === key) return;
    const unread = conversation && items.length > 1 ? !conversation.seen : d && refKey(d) === key ? !d.seen : undefined;
    if (unread === undefined) return;
    marked.current = key;
    if (unread) onAction([openRef], { type: 'seen', value: true });
  });

  if (!openRef) {
    return (
      <section className="pane reader">
        <div className="empty-reader">
          <div>
            <Mail size={44} />
            <div style={{ marginTop: 8 }}>{tr`Scegli un messaggio da leggere`}</div>
            <div className="kbd" style={{ marginTop: 4 }}>
              {tr`j / k scorri · r rispondi · e archivia · b posticipa · # elimina`}
            </div>
          </div>
        </div>
      </section>
    );
  }

  const ref = openRef;
  const replyWith = (kind: ReplyKind, detail: MessageDetail) =>
    void quotableDetail(qc, detail).then(
      (quoted) => onReply(kind, quoted),
      (err: Error) => setLocalError(err.message),
    );
  const changePixel = async (who: string, yes: boolean) => {
    setBusy(true);
    setLocalError(null);
    try {
      qc.setQueryData(['pixelAllowed'], await (yes ? api.allowPixel(who) : api.blockPixel(who)));
      await qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setLocalError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  // Add or remove a sender domain on the image allowlist, then refetch so the server re-decides.
  const changeAllowlist = async (change: () => Promise<DomainName[]>) => {
    setBusy(true);
    setLocalError(null);
    try {
      qc.setQueryData(['imageDomains'], await change());
      await qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setLocalError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const threaded = items.length > 1;
  const seen = threaded ? conversation!.seen : (d?.seen ?? true);
  const flagged = threaded ? conversation!.flagged : (d?.flagged ?? false);
  // The sender whose group to correct: never yourself.
  const sender = (conversation?.from[0] ?? d?.from[0]) || undefined;
  const subject = threaded ? items[0]!.summary!.subject : d?.subject;
  const spam = spamAction(folders, ref.folder);
  // Stays where it is: the server learns and removes the warning.
  const notSpam = async (r: MessageRef) => {
    setLocalError(null);
    try {
      await api.notSpam([r]);
      await Promise.all([['message'], ['messages']].map((queryKey) => qc.invalidateQueries({ queryKey })));
    } catch (err) {
      setLocalError((err as Error).message);
    }
  };

  // Said by the user: it holds for the sender's next mail too.
  const notList = async (address: string, message: MessageRef) => {
    setLocalError(null);
    try {
      await api.setCategory(address, 'notification', message);
      await Promise.all(
        [['message'], ['messages'], ['subscriptions']].map((queryKey) => qc.invalidateQueries({ queryKey })),
      );
    } catch (err) {
      setLocalError((err as Error).message);
    }
  };

  const commands: Commands = {
    seen,
    flagged,
    perform: (a) => onAction([ref], a),
    onForward: isDrafts || !d ? undefined : () => replyWith('forward', d),
    onEvent: onEvent && !isDrafts ? () => onEvent(ref) : undefined,
    account: folders,
    folder: ref.folder,
    spam,
    sender: onCategory && sender,
    category: conversation?.category,
    onCategory: onCategory && sender && ((c) => onCategory(sender.address, c)),
    topics: isDrafts ? undefined : topics,
    topic: conversation?.topic,
    onTopic: onTopic && ((id, sender) => onTopic(ref, id, sender)),
  };
  const inMessage = !!d && isExpanded(primaryKey);

  return (
    <section className="pane reader">
      {/* Back on phones, the draft button, and the commands until the message they hang from is there. */}
      <div className={`reader-toolbar ${isDrafts || !inMessage ? '' : 'vuota'}`}>
        <button className="icon-btn mobile-only" onClick={onBack} title={tr`Indietro`}>
          <ArrowLeft size={20} />
        </button>
        {subject !== undefined && (
          <h2
            className={`reader-oggetto ${entire === primaryKey ? 'intero' : ''}`}
            onClick={() => setEntire(entire === primaryKey ? '' : primaryKey)}
          >
            {subject || tr`(senza oggetto)`}
            {threaded && <span className="msg-count">{items.length}</span>}
          </h2>
        )}
        {isDrafts && (
          <button className="btn" disabled={!d} onClick={() => d && replyWith('editDraft', d)}>
            <PenSquare size={15} /> {tr`Modifica bozza`}
          </button>
        )}
        <span className="spacer" />
        {!inMessage && <MessageMenu commands={commands} snooze={snoozeSignal} />}
      </div>

      <div className="reader-body">
        {localError && <div className="banner error">{localError}</div>}
        <div className="msg-titolo">
          {two && (
            <button
              className="icon-btn solo-largo"
              onClick={onBack}
              title={tr`Chiudi il messaggio`}
              aria-label={tr`Chiudi il messaggio`}
            >
              <ArrowLeft size={19} />
            </button>
          )}
          {subject !== undefined && (
            <h2 className="msg-subject">
              {subject || tr`(senza oggetto)`}
              {threaded && <span className="msg-count">{items.length}</span>}
            </h2>
          )}
          <ColumnsButton inMessage />
        </div>
        {items.length >= ENOUGH && <Summary key={key} thread={items.map((x) => x.ref)} />}
        {items.map((it) => {
          const k = refKey(it.ref);
          return (
            <MessageCard
              key={k}
              msgRef={it.ref}
              commands={commands}
              thread={items.length > 1 ? items.map((x) => x.ref) : undefined}
              snooze={k === primaryKey ? snoozeSignal : undefined}
              summary={it.summary}
              expanded={isExpanded(k)}
              onToggle={threaded ? () => toggle(k) : undefined}
              account={account}
              multipleAccounts={multipleAccounts}
              theme={theme}
              contactPhotos={contactPhotos}
              busy={busy}
              check={
                !isDrafts &&
                !OWN.includes(folders?.folders.find((f) => f.path === it.ref.folder)?.specialUse ?? 'inbox')
              }
              onAllowDomain={(domain) => void changeAllowlist(() => api.addImageDomain(domain))}
              onPixel={(who, yes) => void changePixel(who, yes)}
              onAction={onAction}
              onMailto={onMailto}
              onSpam={spam?.spam ? () => onAction([it.ref], spam.action) : undefined}
              onNotSpam={() => notSpam(it.ref)}
              onNotList={(a, r) => void notList(a, r)}
              onGone={k === key ? onGone : undefined}
            />
          );
        })}
      </div>
      {!isDrafts && (
        <div className="reply-bar">
          {d && toEveryone(d, mine) && (
            <QuickButton
              name={tr`Rispondi a tutti (a)`}
              text={tr`Rispondi a tutti`}
              icon={<ReplyAll size={18} />}
              onClick={() => replyWith('replyAll', d)}
            />
          )}
          <QuickButton
            name={tr`Rispondi (r)`}
            text={tr`Rispondi`}
            icon={<Reply size={18} />}
            first
            disabled={!d}
            onClick={() => d && replyWith('reply', d)}
          />
        </div>
      )}
    </section>
  );
}
