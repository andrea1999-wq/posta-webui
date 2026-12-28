import { useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import {
  AlarmClock,
  ArrowLeft,
  Check,
  CircleAlert,
  Copy,
  Download,
  FolderDown,
  Eye,
  EyeOff,
  ImageOff,
  KeyRound,
  LoaderCircle,
  Mail,
  MailX,
  Moon,
  Paperclip,
  PenSquare,
  Reply,
  ReplyAll,
  ShieldAlert,
  Sun,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type MouseEvent as ReactMouse, type ReactNode } from 'react';
import { conferma } from '../../core/dialogs';
import type { ConversationRow } from '../../../../shared/threads';
import type { AccountFolders, AccountView, AttachmentView, Category, DomainName, MessageAction, MessageDetail, MessageRef, Topic, MessageSummary, Unsubscribe, SpecialUse, MessageCheck } from '../../../../shared/types';
import { api, ApiError } from '../../core/api';
import { aperture } from '../../writing/openings';
import type { ResolvedTheme } from '../../core/hooks';
import { displayName, formatFullDate, formatListDate, formatSize, refKey, toRef } from '../../core/util';
import { Attachments } from './AttachmentViewer';
import { Avatar } from '../../list/components/Avatar';
import { CheckButton, CheckResult, chiediSeBloccato, daMostrare } from './MessageCheck';
import { MessageFrame } from './MessageFrame';
import { MessageMenu, type Comandi } from './MessageMenu';
import { Pixel } from './Pixel';
import { QuickButton } from './QuickButton';
import { useColonne } from '../../appearance/columns';
import { TastoColonne } from '../../appearance/components/ColumnsButton';
import { CasellaDi, Destinatari, Dettagli } from '../../writing/components/Recipients';
import { formatSnoozeTime } from '../../list/snooze';
import { azioneSpam } from '../../sorting/spam';
import { linkify } from '../../writing/mailto';
import { appAndroid } from '../../core/devices';
import { paginaDelPdf } from '../openAfter';
import { downloadFile, downloadLabel, downloadPercent, type DownloadState } from '../download';
import { aTutti } from '../../writing/replies';
import { conLeFoto, fillInlineImages, htmlIntero, pendingParts, useInlineImages, type InlineImageState } from '../../writing/inlineImages';
import { tr } from '../../core/language';
import { esportaPdf, quantaPosta, stampa, type Stampabile } from '../print';

/** After this long, a message that is still loading says so (it gives up at MESSAGE_TIMEOUT_MS). */
const SLOW_LOAD_MS = 8_000;

/** True once `active` has been true for `ms` without a break. */
function useTakingLong(active: boolean, ms: number): boolean {
  const [long, setLong] = useState(false);
  useEffect(() => {
    setLong(false);
    if (!active) return;
    const t = setTimeout(() => setLong(true), ms);
    return () => clearTimeout(t);
  }, [active, ms]);
  return active && long;
}

/**
 * The attachments to list under a message: everything except inline images that are shown in
 * the body. An inline image of a large message that couldn't be shown stays downloadable here.
 */
export function listedAttachments(d: Pick<MessageDetail, 'attachments' | 'partial' | 'html'>, images: ReadonlyMap<string, InlineImageState>): AttachmentView[] {
  if (!d.partial || !d.html) return d.attachments;
  const inBody = new Set(pendingParts(d.html));
  return d.attachments.filter((a) => !a.part || !inBody.has(a.part) || images.get(a.part)?.status === 'failed');
}

/** The spinner shown while a message loads, with a word of explanation if it takes a while. */
export function LoadingMessage({ slow }: { slow: boolean }) {
  return (
    <div className="center loading-message">
      <div className="spinner" />
      {slow && <div className="muted">{tr`Ancora un momento… il server di posta è lento a mandare questo messaggio.`}</div>}
    </div>
  );
}

/**
 * Plain-text body: React escapes everything; only http(s) URLs, mailto: links and email addresses
 * become links. Email links open the composer here instead of another mail program.
 */
export function TextBody({ text, onMailto }: { text: string; onMailto: (mailto: string) => void }) {
  const lines = text.replace(/\r\n/g, '\n').split('\n');
  return (
    <div className="msg-text">
      {lines.map((line, i) => {
        const parts: ReactNode[] = linkify(line).map((p, j) =>
          typeof p === 'string' ? (
            p
          ) : p.mailto ? (
            <a
              key={j}
              href={p.href}
              onClick={(e) => {
                e.preventDefault();
                onMailto(p.href);
              }}
            >
              {p.text}
            </a>
          ) : (
            <a key={j} href={p.href} target="_blank" rel="noopener noreferrer nofollow">
              {p.text}
            </a>
          ),
        );
        return (
          <span key={i} className={/^\s*>/.test(line) ? 'quote' : undefined}>
            {parts}
            {'\n'}
          </span>
        );
      })}
    </div>
  );
}

export type ReplyKind = 'reply' | 'replyAll' | 'forward' | 'editDraft';

/**
 * The version of a message to quote in a reply/forward: with the pictures already seen, embedded.
 * Nothing new is downloaded, tracking pixels stay out and no remote address leaves with the mail.
 */
export async function quotableDetail(qc: QueryClient, d: MessageDetail): Promise<MessageDetail> {
  return conLeFoto(qc, d.remoteContentLoaded ? await qc.fetchQuery({ queryKey: ['message', refKey(d), 'block'], queryFn: () => api.message(d, 'block'), staleTime: 5 * 60_000 }) : d);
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
  miei: string[];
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
  onTopic?: (m: MessageRef, id: string | null, mittente: boolean) => void;
  /** A mailto: link in a plain-text body was clicked. */
  onMailto: (mailto: string) => void;
  onBack: () => void;
  /** The message is gone (404) or its folder's UIDVALIDITY changed (stale). */
  onGone: (stale: boolean) => void;
}

const retry = (n: number, err: Error) => !(err instanceof ApiError && err.status < 500) && n < 1;

export function Reader({ openRef, conversation, account, multipleAccounts, miei, folders, isDrafts, theme, markReadOnOpen, contactPhotos, onAction, snoozeSignal, onReply, topics, onTopic, onCategory, onMailto, onBack, onGone }: Props) {
  const key = openRef ? refKey(openRef) : '';
  const due = useColonne() === 'due';
  const [busy, setBusy] = useState(false);
  /** On phones the subject is next to "Back", on two lines at most until it is touched. */
  const [intero, setIntero] = useState('');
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
    if (conversation?.thread.some((m) => refKey(m) === key)) return conversation.thread.map((m) => ({ ref: toRef(m), summary: m }));
    return [{ ref: openRef }];
  }, [openRef, conversation, key]);
  const primary = openRef ? replyTarget(items.length > 1 ? conversation : undefined, openRef) : null;
  const primaryKey = primary ? refKey(primary) : '';

  // Expanded by default: the newest message and the ones that were unread when the conversation
  // was opened (they stay expanded once read).
  const unreadAtOpen = useRef({ key: '', keys: new Set<string>() });
  if (unreadAtOpen.current.key !== key) unreadAtOpen.current = { key, keys: new Set() };
  for (const it of items) if (it.summary && !it.summary.seen) unreadAtOpen.current.keys.add(refKey(it.ref));
  const isExpanded = (k: string) => toggled.get(k) ?? (items.length === 1 || k === primaryKey || unreadAtOpen.current.keys.has(k));
  const toggle = (k: string) => setToggled((t) => new Map(t).set(k, !isExpanded(k)));

  const qc = useQueryClient();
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
  const cambiaPixel = async (chi: string, si: boolean) => {
    setBusy(true);
    setLocalError(null);
    try {
      qc.setQueryData(['pixelAllowed'], await (si ? api.allowPixel(chi) : api.blockPixel(chi)));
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
  const spam = azioneSpam(folders, ref.folder);
  // Stays where it is: the server learns and removes the warning.
  const nonSpam = async (r: MessageRef) => {
    setLocalError(null);
    try {
      await api.notSpam([r]);
      await Promise.all([['message'], ['messages']].map((queryKey) => qc.invalidateQueries({ queryKey })));
    } catch (err) {
      setLocalError((err as Error).message);
    }
  };

  // Said by the user: it holds for the sender's next mail too.
  const nonLista = async (address: string) => {
    setLocalError(null);
    try {
      await api.setCategory(address, 'notification');
      await Promise.all([['message'], ['messages'], ['subscriptions']].map((queryKey) => qc.invalidateQueries({ queryKey })));
    } catch (err) {
      setLocalError((err as Error).message);
    }
  };

  const comandi: Comandi = {
    seen,
    flagged,
    fai: (a) => onAction([ref], a),
    onInoltra: isDrafts || !d ? undefined : () => replyWith('forward', d),
    account: folders,
    cartella: ref.folder,
    spam,
    sender: onCategory && sender,
    category: conversation?.category,
    onCategory: onCategory && sender && ((c) => onCategory(sender.address, c)),
    topics: isDrafts ? undefined : topics,
    topic: conversation?.topic,
    onTopic: onTopic && ((id, mittente) => onTopic(ref, id, mittente)),
  };
  const nelMessaggio = !!d && isExpanded(primaryKey);

  return (
    <section className="pane reader">
      {/* Back on phones, the draft button, and the commands until the message they hang from is there. */}
      <div className={`reader-toolbar ${isDrafts || !nelMessaggio ? '' : 'vuota'}`}>
        <button className="icon-btn mobile-only" onClick={onBack} title={tr`Indietro`}>
          <ArrowLeft size={20} />
        </button>
        {subject !== undefined && (
          <h2 className={`reader-oggetto ${intero === primaryKey ? 'intero' : ''}`} onClick={() => setIntero(intero === primaryKey ? '' : primaryKey)}>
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
        {!nelMessaggio && <MessageMenu comandi={comandi} posticipa={snoozeSignal} />}
      </div>

      <div className="reader-body">
        {localError && <div className="banner error">{localError}</div>}
        <div className="msg-titolo">
          {due && (
            <button className="icon-btn solo-largo" onClick={onBack} title={tr`Chiudi il messaggio`} aria-label={tr`Chiudi il messaggio`}>
              <ArrowLeft size={19} />
            </button>
          )}
          {subject !== undefined && (
            <h2 className="msg-subject">
              {subject || tr`(senza oggetto)`}
              {threaded && <span className="msg-count">{items.length}</span>}
            </h2>
          )}
          <TastoColonne nelMessaggio />
        </div>
        {items.map((it) => {
          const k = refKey(it.ref);
          return (
            <MessageCard
              key={k}
              msgRef={it.ref}
              comandi={comandi}
              thread={items.length > 1 ? items.map((x) => x.ref) : undefined}
              posticipa={k === primaryKey ? snoozeSignal : undefined}
              summary={it.summary}
              expanded={isExpanded(k)}
              onToggle={threaded ? () => toggle(k) : undefined}
              account={account}
              multipleAccounts={multipleAccounts}
              theme={theme}
              contactPhotos={contactPhotos}
              busy={busy}
              controlla={!isDrafts && !MIE.includes(folders?.folders.find((f) => f.path === it.ref.folder)?.specialUse ?? 'inbox')}
              onAllowDomain={(domain) => void changeAllowlist(() => api.addImageDomain(domain))}
              onPixel={(chi, si) => void cambiaPixel(chi, si)}
              onAction={onAction}
              onMailto={onMailto}
              onSpam={spam?.spam ? () => onAction([it.ref], spam.action) : undefined}
              onNotSpam={() => nonSpam(it.ref)}
              onNonLista={(a) => void nonLista(a)}
              onGone={k === key ? onGone : undefined}
            />
          );
        })}
      </div>
      {!isDrafts && (
        <div className="reply-bar">
          {d && aTutti(d, miei) && <QuickButton nome={tr`Rispondi a tutti (a)`} testo={tr`Rispondi a tutti`} icona={<ReplyAll size={18} />} onClick={() => replyWith('replyAll', d)} />}
          <QuickButton nome={tr`Rispondi (r)`} testo={tr`Rispondi`} icona={<Reply size={18} />} primo disabled={!d} onClick={() => d && replyWith('reply', d)} />
        </div>
      )}
    </section>
  );
}

/**
 * An attachment to download. The server first fetches the whole message from the mail server, so
 * the chip shows that it's working, then the progress, then that the file was saved (or why not).
 */
export function AttachmentChip({ url, attachment: a, initialState = { status: 'idle' }, onApri, etichetta, permesso }: { url: string; attachment: AttachmentView; /** Asked before touching it: false if there's a virus and the user thinks better of it. */ permesso?: () => Promise<boolean>; /** Shown instead of the file name. */ etichetta?: string; initialState?: DownloadState; /** It can be read here: the download becomes a button of its own. */ onApri?: () => void }) {
  const [state, setState] = useState<DownloadState>(initialState);
  const resetTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(resetTimer.current), []);
  const active = state.status === 'preparing' || state.status === 'receiving';
  const label = downloadLabel(state);
  const pct = downloadPercent(state);
  const start = async () => {
    if (active || (permesso && !(await permesso()))) return;
    clearTimeout(resetTimer.current);
    const pagina = paginaDelPdf(url, a);
    void downloadFile(url, a.filename, (s) => {
      setState(s);
      // If it took so long that the browser no longer ties it to the click, it stays in the downloads.
      if (s.status === 'done' && pagina) window.open(pagina, '_blank');
      // "Saved" and errors fade back to the normal chip after a while.
      if (s.status === 'done' || s.status === 'error') resetTimer.current = setTimeout(() => setState({ status: 'idle' }), s.status === 'done' ? 4000 : 8000);
    });
  };
  const title = state.status === 'error' ? tr`${a.filename} non scaricato: ${state.message}` : active ? tr`Scarico ${a.filename}…` : `${a.filename} (${a.mimeType})`;
  const scarica = (
    <a
      className={`attachment ${onApri ? 'solo-scarica ' : ''}${active ? 'downloading' : ''} ${state.status === 'done' ? 'saved' : ''} ${state.status === 'error' ? 'failed' : ''}`}
      href={url}
      download={a.filename}
      title={onApri && title.startsWith(a.filename) && state.status === 'idle' ? tr`Scarica` : title}
      aria-label={onApri && tr`Scarica`}
      aria-busy={active}
      onClick={(e) => {
        // Modified clicks (new tab, save as…) keep the browser's own behaviour.
        // The Android app downloads from the link: a file created in the page can't be saved there.
        if (appAndroid(navigator.userAgent)) return;
        if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
        e.preventDefault();
        void start();
      }}
    >
      {pct !== null && <span className="attachment-progress" style={{ width: `${pct}%` }} />}
      {!onApri && (
        <>
          {etichetta ? <FolderDown size={14} /> : <Paperclip size={14} />}
          <span className="fname">{etichetta ?? a.filename}</span>
        </>
      )}
      {(!onApri || label) && (
        <span className="fsize" aria-live="polite">
          {label ?? formatSize(a.size)}
        </span>
      )}
      {active ? (
        <LoaderCircle size={14} className="spin" />
      ) : state.status === 'done' ? (
        <Check size={14} className="ok" />
      ) : state.status === 'error' ? (
        <CircleAlert size={14} className="err" />
      ) : (
        <Download size={14} className="muted" />
      )}
    </a>
  );
  if (!onApri) return scarica;
  return (
    <span className="attachment-coppia">
      <button className="attachment" onClick={onApri} title={tr`Apri ${a.filename}`}>
        <Paperclip size={14} />
        <span className="fname">{a.filename}</span>
        <span className="fsize">{formatSize(a.size)}</span>
        <Eye size={14} className="muted" />
      </button>
      {scarica}
    </span>
  );
}

/** The one-time code found in the message, to copy without selecting it. */
export function Codice({ codice }: { codice: string }) {
  const [fatto, setFatto] = useState(false);
  return (
    <div className="notice">
      <KeyRound size={16} />
      <span className="grow">
        {tr`Codice monouso`} <b className="codice">{codice}</b>
      </span>
      <button className="btn" onClick={() => void navigator.clipboard?.writeText(codice).then(() => setFatto(true))}>
        {fatto ? <Check size={15} /> : <Copy size={15} />} {fatto ? tr`Copiato` : tr`Copia`}
      </button>
    </div>
  );
}

/** Unsubscribing from a newsletter, the way its sender planned it. Without a yes nothing leaves. */
export function Disiscrivi({ msgRef, come, onMailto, onNonLista }: { msgRef: MessageRef; come: Unsubscribe; onMailto: (mailto: string) => void; onNonLista?: () => void }) {
  const [stato, setStato] = useState<'' | 'chiede' | 'fatto' | { errore: string }>('');
  const chiedi = async () => {
    if (!(await conferma(tr`Chiedere a ${come.kind === 'clic' ? come.host : ''} di non mandarti più questi messaggi?`, tr`Chiedi`, { testo: tr`Chi li manda saprà che li hai aperti. Se è spam, meglio di no.` }))) return;
    setStato('chiede');
    api.unsubscribe(msgRef).then(
      () => setStato('fatto'),
      (e: Error) => setStato({ errore: e.message }),
    );
  };
  if (stato === 'fatto') return <div className="notice"><Check size={16} /><span className="grow">{tr`Richiesta accettata. Può servire qualche giorno perché smettano.`}</span></div>;
  return (
    <div className="notice">
      <MailX size={16} />
      <span className={`grow ${typeof stato === 'object' ? 'error-text' : ''}`}>{typeof stato === 'object' ? stato.errore : tr`È una newsletter o una lista.`}</span>
      <span className="notice-tasti">
      {come.kind === 'pagina' ? (
        <a className="btn" href={come.url} target="_blank" rel="noopener noreferrer nofollow" title={tr`Apre ${come.host}`}>
          {tr`Disiscriviti sul sito`}
        </a>
      ) : (
        <button className="btn" disabled={stato === 'chiede'} title={come.kind === 'mail' ? tr`Prepara il messaggio da spedire` : undefined} onClick={() => (come.kind === 'mail' ? onMailto(come.mailto) : chiedi())}>
          {stato === 'chiede' ? tr`Chiedo…` : tr`Disiscriviti`}
        </button>
      )}
      {onNonLista && (
        <button className="btn ghost" onClick={onNonLista} title={tr`Vale per tutte le mail di questo mittente`}>
          {tr`Non è una newsletter`}
        </button>
      )}
      </span>
    </div>
  );
}

/** The message looks like spam: why, and what to do about it. */
export function SembraSpam({ motivi, onSpam, onNotSpam }: { motivi: string[]; onSpam?: () => void; onNotSpam: () => Promise<void> }) {
  const [attesa, setAttesa] = useState(false);
  return (
    <div className="notice spam">
      <ShieldAlert size={16} />
      <span className="grow">
        <b>{tr`Sembra spam.`}</b> {motivi.join(' ')}
      </span>
      {onSpam && (
        <button className="btn" onClick={onSpam}>
          {tr`È spam`}
        </button>
      )}
      <button className="btn" disabled={attesa} onClick={() => { setAttesa(true); void onNotSpam().finally(() => setAttesa(false)); }}>
        {tr`Non è spam`}
      </button>
    </div>
  );
}

const MIE: SpecialUse[] = ['sent', 'drafts'];

/** One message of the open conversation: just a summary line when collapsed. */
function MessageCard({
  msgRef,
  summary,
  expanded,
  onToggle,
  account,
  multipleAccounts,
  theme,
  contactPhotos,
  busy,
  controlla,
  comandi,
  thread,
  posticipa,
  onAllowDomain,
  onPixel,
  onAction,
  onMailto,
  onSpam,
  onNotSpam,
  onNonLista,
  onGone,
}: {
  msgRef: MessageRef;
  summary?: MessageSummary;
  expanded: boolean;
  /** Present in a conversation of several messages: collapse/expand this one. */
  onToggle?: () => void;
  account: AccountView | undefined;
  multipleAccounts: boolean;
  theme: ResolvedTheme;
  contactPhotos: boolean;
  busy: boolean;
  /** Checked by itself when opened: not what the user wrote. */
  controlla: boolean;
  /** For the whole conversation, from any of its messages. */
  comandi: Comandi;
  /** The conversation's messages, oldest first, when there's more than one. */
  thread?: MessageRef[];
  posticipa?: number;
  onAllowDomain: (domain: string) => void;
  onPixel: (chi: string, si: boolean) => void;
  onAction: (refs: MessageRef[], action: MessageAction) => void;
  onMailto: (mailto: string) => void;
  /** Absent if the mailbox has no Spam folder. */
  onSpam?: () => void;
  onNotSpam: () => Promise<void>;
  /** This sender doesn't write newsletters. */
  onNonLista: (address: string) => void;
  /** Only for the open message: it is gone or its folder changed. */
  onGone?: (stale: boolean) => void;
}) {
  const qc = useQueryClient();
  const [remote, setRemote] = useState<'auto' | 'load' | 'pixel'>('auto');
  const [modeOverride, setModeOverride] = useState<'dark' | 'paper' | null>(null);
  const [showText, setShowText] = useState(false);
  const [headOpen, setHeadOpen] = useState(false);
  /** The names, sender or recipients, open the addresses; in a conversation they must not fold the message. Whoever is selecting an address to copy it doesn't close them. */
  /** Worth saying only to whoever has more than one. */
  const sua = multipleAccounts ? account : undefined;
  const mostraIndirizzi = (e: ReactMouse) => {
    e.stopPropagation();
    if (window.getSelection()?.isCollapsed !== false) setHeadOpen((o) => !o);
  };
  /** Asked with the button; `avvisato`: the warning that came up by itself was closed. */
  const [checking, setChecking] = useState(false);
  const [avvisato, setAvvisato] = useState(false);
  const q = useQuery({
    queryKey: ['message', refKey(msgRef), remote],
    queryFn: () => api.message(msgRef, remote),
    enabled: expanded,
    staleTime: 5 * 60_000,
    retry,
  });
  const d = q.data;
  // After the message, so it isn't slowed down. Never repeated by itself: a message doesn't change.
  const check = useQuery({ queryKey: ['check', refKey(msgRef)], queryFn: () => api.checkMessage(msgRef), enabled: checking || (controlla && expanded && !!d), staleTime: Infinity, retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false });
  const mostra = daMostrare(checking, avvisato, check.data);
  /** The check may still be running: a virus is worth a short wait, but not a long one. */
  const permesso = async (nomi: string[]) => {
    if (check.isFetching) await Promise.race([check.refetch({ cancelRefetch: false }), new Promise((ok) => setTimeout(ok, 10_000))]);
    return chiediSeBloccato(qc.getQueryData<MessageCheck>(['check', refKey(msgRef)]), nomi);
  };
  const chiudiControllo = () => {
    setChecking(false);
    setAvvisato(true);
  };
  const images = useInlineImages(msgRef, d);
  const html = useMemo(() => (d?.html && d.partial ? fillInlineImages(d.html, images) : (d?.html ?? null)), [d?.html, d?.partial, images]);
  const slow = useTakingLong(q.isLoading, SLOW_LOAD_MS);

  useEffect(() => {
    if (onGone && q.error instanceof ApiError && (q.error.stale || q.error.status === 404)) onGone(q.error.stale);
  }, [q.error, onGone]);

  /** As it is shown now: with or without images, HTML or text. */
  const daStampare = (m: MessageDetail): Stampabile => ({ ...m, html: showText ? null : html, attachments: listedAttachments(m, images) });
  const [carta, setCarta] = useState<{ fa?: string; errore?: string } | null>(null);
  const suCarta = async (pdf: boolean) => {
    if (!d || carta?.fa) return;
    const quanta = thread ? await quantaPosta(pdf ? tr`Che cosa vuoi esportare in PDF?` : tr`Che cosa vuoi stampare?`, thread.length) : 'una';
    if (!quanta) return;
    setCarta({ fa: pdf ? tr`Preparo il PDF…` : tr`Preparo la stampa…` });
    try {
      // Also for this one alone: a picture still loading would end up on paper as a spinner.
      const l = await Promise.all(
        (quanta === 'tutta' ? thread! : [msgRef]).map(async (r): Promise<Stampabile> => {
          const mia = refKey(r) === refKey(msgRef);
          const m = mia ? d : await qc.fetchQuery({ queryKey: ['message', refKey(r), 'auto'], queryFn: () => api.message(r, 'auto'), staleTime: 5 * 60_000 });
          const { html, stati } = await htmlIntero(qc, r, m);
          return { ...daStampare(m), html: mia && showText ? null : html, attachments: listedAttachments(m, stati) };
        }),
      );
      if (pdf) await esportaPdf(...l);
      else stampa(...l);
      setCarta(null);
    } catch (err) {
      setCarta({ errore: (err as Error).message });
    }
  };
  const aMe = sua && d?.to.some((a) => a.address.toLowerCase() === sua.email.toLowerCase());
  // Against the theme too: on white with a dark one, on dark with a light one.
  const mode = theme === 'light' ? (modeOverride === 'dark' ? 'dark' : 'light') : (modeOverride ?? 'dark');

  if (!expanded && summary) {
    const from = summary.from[0];
    return (
      <button className="msg-card msg-collapsed" onClick={onToggle} title={tr`Mostra questo messaggio`}>
        <Avatar address={from} small photos={contactPhotos} />
        <span className="msg-collapsed-from">{displayName(from) || tr`(mittente sconosciuto)`}</span>
        <span className="msg-collapsed-snippet">{summary.snippet}</span>
        <span className="msg-date">{formatListDate(summary.date)}</span>
      </button>
    );
  }

  return (
    <article className="msg-card">
      {q.isLoading && <LoadingMessage slow={slow} />}
      {q.error && !q.isFetching && (
        <div className="banner error">
          <span className="grow">{(q.error as Error).message}</span>
          <button className="btn" onClick={() => void q.refetch()}>
            {tr`Riprova`}
          </button>
        </div>
      )}
      {d && (
        <>
          {/* In a conversation, clicking the header folds the message away again. */}
          <div className={`msg-head ${headOpen ? 'open' : ''} ${onToggle ? 'foldable' : ''}`} onClick={onToggle}>
            <Avatar address={d.from[0]} photos={contactPhotos} />
            <div className="msg-meta">
              {/* On phones the addresses and recipients fold away; tapping the sender shows them. */}
              <div className="msg-from">
                <button
                  className="msg-from-toggle"
                  aria-expanded={headOpen}
                  title={tr`Mostra dettagli`}
                  onClick={mostraIndirizzi}
                >
                  {displayName(d.from[0]) || tr`(mittente sconosciuto)`}
                </button>{' '}
                {d.from[0]?.name && <span className="addr">&lt;{d.from[0].address}&gt;</span>}
              </div>
              <div className={`msg-to ${sua ? 'has-account' : ''}${aMe ? ' a-me' : ''}`} onClick={mostraIndirizzi}>
                <Destinatari to={d.to} cc={d.cc} bcc={d.bcc} />
                {sua && <CasellaDi c={sua} />}
              </div>
            </div>
            <div className="msg-date">
              <span className="desktop-only">{formatFullDate(d.date)}</span>
              <span className="mobile-only">{formatListDate(d.date)}</span>
            </div>
            <CheckButton
              check={check.data}
              open={mostra}
              onClick={(e) => {
                e.stopPropagation();
                if (mostra) chiudiControllo();
                else setChecking(true);
              }}
            />
            {d.html && !showText && (
              <button
                className="icon-btn check-btn"
                title={mode === 'dark' ? tr`Messaggio su sfondo bianco` : tr`Messaggio su sfondo scuro`}
                aria-label={mode === 'dark' ? tr`Messaggio su sfondo bianco` : tr`Messaggio su sfondo scuro`}
                onClick={(e) => {
                  e.stopPropagation();
                  setModeOverride(mode === 'dark' ? 'paper' : 'dark');
                }}
              >
                {mode === 'dark' ? <Sun size={17} /> : <Moon size={17} />}
              </button>
            )}
            <Pixel d={d} busy={busy} onOra={() => setRemote('pixel')} onPermetti={onPixel} />
            <MessageMenu comandi={comandi} posticipa={posticipa} testo={showText} onTesto={d.html && d.text ? setShowText : undefined} onStampa={() => void suCarta(false)} onPdf={() => void suCarta(true)} />
          </div>
          {headOpen && <Dettagli from={d.from} to={d.to} cc={d.cc} bcc={d.bcc} data={formatFullDate(d.date)} casella={sua} />}

          {carta && (
            <div className="notice" role="status">
              {carta.fa && <div className="spinner" />}
              <span className="grow">{carta.fa ?? carta.errore}</span>
              {carta.errore && (
                <button type="button" className="link-btn" onClick={() => setCarta(null)}>
                  {tr`Chiudi`}
                </button>
              )}
            </div>
          )}
          {mostra && <CheckResult check={check.data} loading={check.isFetching} error={check.error as Error | null} onClose={chiudiControllo} onRetry={() => void check.refetch()} />}

          {d.snoozedUntil && (
            <div className="notice">
              <AlarmClock size={16} />
              <span className="grow">
                {tr`Posticipato: torna nella posta in arrivo ${formatSnoozeTime(d.snoozedUntil)}.`}
              </span>
              <button className="btn" onClick={() => onAction([msgRef], { type: 'unsnooze' })}>
                {tr`Riporta ora`}
              </button>
            </div>
          )}

          {d.html && d.remoteContentBlocked > 0 && !d.remoteContentLoaded ? (
            <div className="notice">
              <ImageOff size={16} />
              <span className="grow">
                {d.allowlistSkipped === 'dmarc-fail' && d.senderDomain
                  ? tr`Attenzione: il controllo del mittente (DMARC) per ${d.senderDomain.display} è fallito. Immagini bloccate.`
                  : tr`Contenuti esterni bloccati (${d.remoteContentBlocked}) per proteggere la tua privacy.`}
              </span>
              <button className="btn" onClick={() => setRemote('load')}>
                {tr`Mostra immagini`}
              </button>
              {d.senderDomain && !d.allowlistSkipped && (
                <button
                  className="btn ghost"
                  disabled={busy}
                  title={tr`Mostra sempre le immagini di questo dominio e dei suoi sottodomini`}
                  onClick={() => onAllowDomain(d.senderDomain!.domain)}
                >
                  {tr`Sempre da ${d.senderDomain.display}`}
                </button>
              )}
            </div>
          ) : null}

          {d.spam && <SembraSpam motivi={d.spam} onSpam={onSpam} onNotSpam={onNotSpam} />}
          {d.reads && (
            <div className="notice">
              {d.reads.opens ? <Eye size={16} /> : <EyeOff size={16} />}
              <span className="grow">{aperture(d.reads, d.to.length + d.cc.length + d.bcc.length > 1)}</span>
            </div>
          )}

          {d.unsubscribe && <Disiscrivi msgRef={msgRef} come={d.unsubscribe} onMailto={onMailto} onNonLista={d.from[0] && (() => onNonLista(d.from[0]!.address))} />}
          {d.code && <Codice codice={d.code} />}

          <Attachments permesso={permesso} msgRef={msgRef} list={listedAttachments(d, images)} subject={d.subject} theme={theme} onMailto={onMailto} />

          {html && !showText ? (
            <div className={`msg-frame-wrap ${mode === 'paper' ? 'paper' : mode === 'dark' && theme === 'light' ? 'notte' : ''}`}>
              <MessageFrame html={html} css={d.css} mode={mode} designed={d.htmlStyle === 'designed'} themeKey={theme} coda={90} />
            </div>
          ) : (
            <TextBody text={d.text ?? ''} onMailto={onMailto} />
          )}
        </>
      )}
    </article>
  );
}
