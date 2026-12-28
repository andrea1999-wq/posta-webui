import { useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import {
  AlarmClock,
  Archive,
  ArrowLeft,
  BookOpen,
  Check,
  CircleAlert,
  CloudOff,
  Copy,
  Download,
  Eye,
  EyeOff,
  Sun,
  KeyRound,
  Forward,
  ImageOff,
  MailX,
  LoaderCircle,
  Mail,
  Moon,
  Paperclip,
  PenSquare,
  Reply,
  ReplyAll,
  ShieldAlert,
  Trash2,
  FolderDown,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type MouseEvent as ReactMouseEvent, type ReactNode } from 'react';
import { conferma } from '../dialogs';
import type { ConversationRow } from '../../../shared/threads';
import type { AccountFolders, AccountView, Address, AttachmentView, MessageCheck, Category, DomainName, MessageAction, MessageDetail, MessageRef, MessageSummary, Topic, Unsubscribe, SpecialUse } from '../../../shared/types';
import { api, ApiError } from '../api';
import { aperture } from '../openings';
import type { ResolvedTheme } from '../hooks';
import { isAway } from '../offline';
import { displayName, formatFullDate, formatListDate, formatSize, refKey, toRef } from '../util';
import { Avatar } from './Avatar';
import { CheckButton, CheckResult, chiediSeBloccato, daMostrare } from './MessageCheck';
import { Attachments, EmlView, PecNotice, pecOriginal, PrintButtons, useEml } from './Eml';
import { MessageFrame } from './MessageFrame';
import { MessageMenu, type Comandi } from './MessageMenu';
import { Pixel } from './Pixel';
import { formatSnoozeTime } from '../snooze';
import { markUnsubscribed } from '../messageActions';
import { azioneSpam } from '../spam';
import { linkify } from '../mailto';
import { appAndroid, appSalva } from '../devices';
import { daSchermo } from '../uiSize';
import { createPortal } from 'react-dom';
import { downloadFile, downloadLabel, downloadPercent, type DownloadState, perApp, type PerApp, saveWithLink } from '../download';
import { conLeFoto, fillInlineImages, pendingParts, useInlineImages, type InlineImageState } from '../inlineImages';
import { exportPdf, print, printDocument, printTitle } from '../print';
import { tr } from '../language';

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
  return conLeFoto(qc, d.remoteContentLoaded ? await qc.fetchQuery({ queryKey: ['message', refKey(d), 'block'], queryFn: () => api.message(d, 'block'), staleTime: 0 }) : d);
}

/** The message a reply goes to, like Gmail: the newest one of the conversation. */
export function replyTarget(conversation: ConversationRow | undefined, openRef: MessageRef): MessageRef {
  const last = conversation?.thread.at(-1);
  return last ? toRef(last) : openRef;
}

interface Props {
  /** Prepares an appointment from a message; absent without a calendar to write in. */
  onEvento?: (r: MessageRef) => void;
  openRef: MessageRef | null;
  /** The list row of the open message: its whole conversation. Absent e.g. for a deep link. */
  conversation?: ConversationRow;
  account: AccountView | undefined;
  /** The user has more than one account, so which one received the message is worth showing. */
  multipleAccounts: boolean;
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
  /** The categories, if they are on, and how to correct a message's own. */
  topics?: Topic[];
  onTopic?: (m: MessageRef, id: string | null, mittente: boolean) => void;
  /** A mailto: link in a plain-text body was clicked. */
  onMailto: (mailto: string) => void;
  onBack: () => void;
  /** The message is gone (404) or its folder's UIDVALIDITY changed (stale). */
  onGone: (stale: boolean) => void;
}

const retry = (n: number, err: Error) => !(err instanceof ApiError && err.status < 500) && n < 1;

export function Reader({ openRef, conversation, account, multipleAccounts, folders, isDrafts, theme, markReadOnOpen, contactPhotos, onAction, snoozeSignal, onReply, onCategory, topics, onTopic, onMailto, onBack, onGone, onEvento }: Props) {
  const key = openRef ? refKey(openRef) : '';
  const [busy, setBusy] = useState(false);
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
    if (!markReadOnOpen || !openRef || marked.current === key || isAway()) return;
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

  /** What can be done with the conversation, in the "More" menu of the newest message. */
  const comandi: Comandi = {
    seen,
    flagged,
    fai: (a) => onAction([ref], a),
    onInoltra: !isDrafts && d ? () => replyWith('forward', d) : undefined,
    account: folders,
    cartella: ref.folder,
    spam,
    sender,
    category: conversation?.category,
    onCategory: onCategory && sender && ((c) => onCategory(sender.address, c)),
    topics: isDrafts ? undefined : topics,
    topic: conversation?.topic,
    onTopic: onTopic && ((id, mittente) => onTopic(ref, id, mittente)),
  };

  return (
    <section className="pane reader">
      <div className="reader-toolbar">
        <button className="icon-btn mobile-only" onClick={onBack} title={tr`Indietro`}>
          <ArrowLeft size={20} />
        </button>
        {isDrafts ? (
          <button className="btn" disabled={!d} onClick={() => d && replyWith('editDraft', d)}>
            <PenSquare size={15} /> {tr`Modifica bozza`}
          </button>
        ) : (
          <div className="gruppo desktop-only">
            <button className="icon-btn" title={tr`Rispondi (r)`} disabled={!d} onClick={() => d && replyWith('reply', d)}>
              <Reply size={17} />
            </button>
            <button className="icon-btn" title={tr`Rispondi a tutti (a)`} disabled={!d} onClick={() => d && replyWith('replyAll', d)}>
              <ReplyAll size={17} />
            </button>
            <button className="icon-btn" title={tr`Inoltra (f)`} disabled={!d} onClick={() => d && replyWith('forward', d)}>
              <Forward size={17} />
            </button>
          </div>
        )}
        <span className="spacer" />
        <div className="gruppo">
        <button className="icon-btn" title={tr`Archivia (e)`} onClick={() => onAction([ref], { type: 'archive' })}>
          <Archive size={17} />
        </button>
        <button className="icon-btn" title={tr`Elimina (#)`} onClick={() => onAction([ref], { type: 'delete' })}>
          <Trash2 size={17} />
        </button>
        </div>
      </div>

      <div className="reader-body">
        {localError && <div className="banner error">{localError}</div>}
        {subject !== undefined && (
          <h2 className="msg-subject">
            {subject || tr`(senza oggetto)`}
            {threaded && <span className="msg-count">{items.length}</span>}
          </h2>
        )}
        {items.map((it) => {
          const k = refKey(it.ref);
          return (
            <MessageCard
              key={k}
              msgRef={it.ref}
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
              onEvento={onEvento}
              comandi={k === primaryKey ? comandi : undefined}
              posticipa={k === primaryKey ? snoozeSignal : undefined}
              onGone={k === key ? onGone : undefined}
            />
          );
        })}
      </div>
      {!isDrafts && (
        <div className="reply-bar mobile-only">
          <button className="btn" disabled={!d} onClick={() => d && replyWith('reply', d)}>
            <Reply size={16} /> {tr`Rispondi`}
          </button>
          <button className="btn" disabled={!d} onClick={() => d && replyWith('replyAll', d)}>
            <ReplyAll size={16} /> {tr`Tutti`}
          </button>
          <button className="btn" disabled={!d} onClick={() => d && replyWith('forward', d)}>
            <Forward size={16} /> {tr`Inoltra`}
          </button>
        </div>
      )}
    </section>
  );
}

/**
 * An attachment to download. The server first fetches the whole message from the mail server, so
 * the chip shows that it's working, then the progress, then that the file was saved (or why not).
 * With `onOpen` (what can be read here) a click on the name opens it, as on Android, and the arrow beside it downloads.
 */
export function AttachmentChip({ consent, url, attachment: a, onOpen, onSaved, initialState = { status: 'idle' } }: { consent?: () => Promise<boolean>; url: string; attachment: AttachmentView; onOpen?: () => void; /** Once it is downloaded, here in the browser. */ onSaved?: (file: Blob) => void; initialState?: DownloadState }) {
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [state, setState] = useState<DownloadState>(initialState);
  const resetTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(resetTimer.current), []);
  const active = state.status === 'preparing' || state.status === 'receiving';
  const label = downloadLabel(state);
  const pct = downloadPercent(state);
  const start = async (cosa?: PerApp) => {
    if (consent && !await consent()) return;
    if (active) return;
    clearTimeout(resetTimer.current);
    void downloadFile(
      url,
      cosa ? perApp(cosa, a.filename) : a.filename,
      (s) => {
        // Where it goes is still to be said: "saved" comes from the app, afterwards.
        if (s.status === 'done' && cosa === 'salva') return setState({ status: 'idle' });
        setState(s);
        // "Saved" and errors fade back to the normal chip after a while.
        if (s.status === 'done' || s.status === 'error') resetTimer.current = setTimeout(() => setState({ status: 'idle' }), s.status === 'done' ? 4000 : 8000);
      },
      {
        save: (b, n) => {
          saveWithLink(b, n);
          if (!cosa) onSaved?.(b);
        },
      },
    );
  };
  const title = state.status === 'error' ? tr`${a.filename} non scaricato: ${state.message}` : active ? tr`Scarico ${a.filename}…` : `${a.filename} (${a.mimeType})`;
  // Modified clicks (new tab, save as…) keep the browser's own behaviour.
  const semplice = (e: ReactMouseEvent) => e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;
  const scarica = (e: ReactMouseEvent) => {
    // The Android app downloads from the link: a file created in the page can't be saved there.
    if (!consent && (appAndroid(navigator.userAgent) || !semplice(e))) return;
    e.preventDefault();
    start();
  };
  const segno = active ? (
    <LoaderCircle size={14} className="spin" />
  ) : state.status === 'done' ? (
    <Check size={14} className="ok" />
  ) : state.status === 'error' ? (
    <CircleAlert size={14} className="err" />
  ) : (
    <Download size={14} className="muted" />
  );
  const nome = (
    <a
      className={`attachment ${active ? 'downloading' : ''} ${state.status === 'done' ? 'saved' : ''} ${state.status === 'error' ? 'failed' : ''}`}
      href={consent ? undefined : url} role={consent ? "button" : undefined} tabIndex={consent ? 0 : undefined} onKeyDown={e => { if (consent && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); e.currentTarget.click(); } }}
      download={a.filename}
      title={title}
      aria-busy={active}
      onClick={(e) => {
        if (!onOpen) return scarica(e);
        e.preventDefault();
        if (consent) void consent().then(ok => { if (ok) onOpen(); }); else onOpen();
      }}
    >
      {pct !== null && <span className="attachment-progress" style={{ width: `${pct}%` }} />}
      <Paperclip size={14} />
      <span className="fname">{a.filename}</span>
      <span className="fsize" aria-live="polite">
        {label ?? formatSize(a.size)}
      </span>
      {onOpen ? <BookOpen size={14} className="muted" /> : segno}
    </a>
  );
  // Only in the Windows app: elsewhere a right click belongs to the browser, and only the app can ask where to save.
  const destro = typeof navigator !== 'undefined' && appSalva(navigator.userAgent) && /Windows/.test(navigator.userAgent);
  if (!onOpen && !destro) return nome;
  const pezzi = (
    <>
      {nome}
      {onOpen && <a className="attachment solo-scarica" href={consent ? undefined : url} role={consent ? "button" : undefined} tabIndex={consent ? 0 : undefined} onKeyDown={e => { if (consent && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); e.currentTarget.click(); } }} download={a.filename} title={tr`Scarica`} aria-label={`${tr`Scarica`} ${a.filename}`} onClick={scarica}>
        {segno}
      </a>}
      {menu && (
        <AttachmentMenu {...menu} onClose={() => setMenu(null)}>
          <button autoFocus onClick={async () => { if (!onOpen) return start('apri'); if (!consent || await consent()) onOpen(); }}><BookOpen size={16} /> {tr`Apri`}</button>
          <button onClick={() => start()}><Download size={16} /> {tr`Scarica`}</button>
          <button onClick={() => start('salva')}><FolderDown size={16} /> {tr`Salva con nome…`}</button>
        </AttachmentMenu>
      )}
    </>
  );
  if (!destro) return pezzi;
  return (
    <span
      className="allegato"
      onContextMenu={(e) => {
        e.preventDefault();
        setMenu({ x: Math.max(8, Math.min(daSchermo(e.clientX), daSchermo(window.innerWidth) - 230)), y: Math.max(8, Math.min(daSchermo(e.clientY), daSchermo(window.innerHeight) - 150)) });
      }}
    >
      {pezzi}
    </span>
  );
}
/** Where the pointer is, over everything; any choice closes it, like a click elsewhere. */
function AttachmentMenu({ x, y, onClose, children }: { x: number; y: number; onClose: () => void; children: ReactNode }) {
  const chiudi = useRef(onClose);
  chiudi.current = onClose;
  useEffect(() => {
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !(e.target as Element | null)?.closest?.('.attachment-menu')) chiudi.current();
    };
    const kinds = ['mousedown', 'touchstart', 'keydown', 'scroll', 'resize', 'blur'];
    for (const k of kinds) window.addEventListener(k, close, true);
    return () => kinds.forEach((k) => window.removeEventListener(k, close, true));
  }, []);
  return createPortal(
    <div className="menu folder-menu attachment-menu" style={{ left: x, top: y }} onClick={onClose} onContextMenu={(e) => e.preventDefault()}>
      {children}
    </div>,
    document.body,
  );
}

/** Unsubscribing from a newsletter, the way its sender planned it. Without a yes nothing leaves. */
export function Disiscrivi({ msgRef, come, forged, done, onDone, onMailto }: { msgRef: MessageRef; come: Unsubscribe; forged?: boolean; done?: boolean; onDone?: () => void; onMailto: (mailto: string) => void }) {
  const [stato, setStato] = useState<'' | 'chiede' | 'fatto' | { errore: string }>('');
  const chiedi = async () => {
    if (!(await conferma(tr`Chiedere a ${come.kind === 'clic' ? come.host : ''} di non mandarti più questi messaggi?`, tr`Chiedi`, { testo: forged ? tr`Il mittente potrebbe essere falso. Se non lo conosci, la richiesta conferma solo che il tuo indirizzo è in uso.` : tr`Chi li manda saprà che li hai aperti. Se è spam, meglio di no.` }))) return;
    setStato('chiede');
    api.unsubscribe(msgRef, forged).then(
      () => {
        setStato('fatto');
        onDone?.();
      },
      (e: Error) => setStato({ errore: e.message }),
    );
  };
  if (done || stato === 'fatto') return <div className="notice"><Check size={16} /><span className="grow">{tr`Disiscritto: può servire qualche giorno perché smettano.`}</span></div>;
  return (
    <div className="notice">
      <MailX size={16} />
      <span className={`grow ${typeof stato === 'object' ? 'error-text' : ''}`}>{typeof stato === 'object' ? stato.errore : forged ? tr`È una newsletter, ma il mittente potrebbe essere falso. Disiscriviti solo se lo conosci.` : tr`È una newsletter o una lista.`}</span>
      {come.kind === 'pagina' ? (
        <a className="btn" href={come.url} target="_blank" rel="noopener noreferrer nofollow" title={tr`Apre ${come.host}`}>
          {tr`Disiscriviti sul sito`}
        </a>
      ) : (
        <button className="btn" disabled={stato === 'chiede'} title={come.kind === 'mail' ? tr`Prepara il messaggio da spedire` : undefined} onClick={() => (come.kind === 'mail' ? onMailto(come.mailto) : chiedi())}>
          {stato === 'chiede' ? tr`Chiedo…` : tr`Disiscriviti`}
        </button>
      )}
    </div>
  );
}

/** A one-time code: one tap and it is ready to paste. */
export function Codice({ codice }: { codice: string }) {
  const [copiato, setCopiato] = useState<boolean | null>(null);
  useEffect(() => {
    if (copiato === null) return;
    const t = setTimeout(() => setCopiato(null), 3000);
    return () => clearTimeout(t);
  }, [copiato]);
  return (
    <div className="notice">
      <KeyRound size={16} />
      <span className="grow">
        {tr`Codice`} <b className="codice">{codice}</b>
      </span>
      <button className="btn primary" aria-live="polite" onClick={() => void navigator.clipboard.writeText(codice).then(() => setCopiato(true), () => setCopiato(false))}>
        {copiato ? <Check size={15} /> : <Copy size={15} />} {copiato === null ? tr`Copia codice` : copiato ? tr`Copiato` : tr`Copia non riuscita`}
      </button>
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

/** A whole address: a click copies it. */
function Dettagli({from,to,cc,bcc,data,casella}: Pick<MessageDetail, 'from'|'to'|'cc'|'bcc'> & {data:string; casella?:AccountView}) {
  const rows: [string,Address[]][] = [[tr`Da`,from],[tr`A`,to],['Cc',cc],[tr`Ccn`,bcc]];
  return <dl className="msg-dettagli">
    {rows.filter(([,a])=>a.length).map(([nome,l])=><div key={nome}><dt>{nome}</dt><dd>{l.map((a,i)=><span key={i}>{a.name} <Indirizzo a={a.address}/></span>)}</dd></div>)}
    <div><dt>{tr`Data`}</dt><dd>{data}</dd></div>
    {casella && <div><dt>{tr`Casella`}</dt><dd><Indirizzo a={casella.email || casella.name}/></dd></div>}
  </dl>;
}

function Indirizzo({ a }: { a: string }) {
  const [copiato, setCopiato] = useState(false);
  useEffect(() => {
    if (!copiato) return;
    const t = window.setTimeout(() => setCopiato(false), 1500);
    return () => window.clearTimeout(t);
  }, [copiato]);
  return (
    <button
      type="button"
      className={`indirizzo ${copiato ? 'copiato' : ''}`}
      title={tr`Copia`}
      onClick={(e) => {
        e.stopPropagation();
        void navigator.clipboard?.writeText(a).then(() => setCopiato(true), () => {});
      }}
    >
      {a}
      {copiato && <span role="status"> <Check size={13} /> {tr`Copiato`}</span>}
    </button>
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
  onAllowDomain,
  onPixel,
  onAction,
  onMailto,
  onSpam,
  onNotSpam,
  onEvento,
  comandi,
  posticipa,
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
  onAllowDomain: (domain: string) => void;
  onPixel: (chi: string, si: boolean) => void;
  onAction: (refs: MessageRef[], action: MessageAction) => void;
  onMailto: (mailto: string) => void;
  /** Absent if the mailbox has no Spam folder. */
  onSpam?: () => void;
  onNotSpam: () => Promise<void>;
  /** Only for the newest message: what can be done with the conversation. */
  onEvento?: (r: MessageRef) => void;
  comandi?: Comandi;
  posticipa?: number;
  /** Only for the open message: it is gone or its folder changed. */
  onGone?: (stale: boolean) => void;
}) {
  const [remote, setRemote] = useState<'auto' | 'load' | 'pixel'>('auto');
  const [modeOverride, setModeOverride] = useState<'dark' | 'paper' | null>(null);
  const [showText, setShowText] = useState(false);
  const qc = useQueryClient();
  const sua = multipleAccounts ? account : undefined;
  const [headOpen, setHeadOpen] = useState(false);
  /** The names, sender or recipients, show the whole addresses; in a conversation they must not fold the message. Whoever is selecting an address doesn't close them. */
  const mostraIndirizzi = (e: ReactMouseEvent) => {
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
  const soloIo = sua?.email && d?.to.length === 1 && !d.cc.length && d.to[0]?.address.toLowerCase() === sua.email.toLowerCase();
  // After the message, so it isn't slowed down. Never repeated by itself: a message doesn't change.
  const check = useQuery({ queryKey: ['check', refKey(msgRef)], queryFn: () => api.checkMessage(msgRef), enabled: checking || (controlla && expanded && !!d && !d.saved), staleTime: Infinity, retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false });
  const mostra = daMostrare(checking, avvisato, check.data);
  /** The check may still be running: a virus is worth a short wait, but not a long one. */
  const permesso = async (nomi: string[]) => {
    if (check.isFetching) {
      await Promise.race([check.refetch({ cancelRefetch: false }), new Promise((ok) => setTimeout(ok, 10_000))]);
      if (qc.isFetching({ queryKey: ['check', refKey(msgRef)] })) { setChecking(true); return false; }
    }
    return chiediSeBloccato(qc.getQueryData<MessageCheck>(['check', refKey(msgRef)]), nomi);
  };
  const chiudiControllo = () => {
    setChecking(false);
    setAvvisato(true);
  };
  const images = useInlineImages(msgRef, d);
  const html = useMemo(() => (d?.html && d.partial ? fillInlineImages(d.html, images) : (d?.html ?? null)), [d?.html, d?.partial, images]);
  const slow = useTakingLong(q.isLoading, SLOW_LOAD_MS);
  // Certified mail: the real message is attached to the provider's envelope, so it is shown in its place.
  const originale = d && pecOriginal(d);
  const eml = useEml(msgRef, originale, []);
  const [apriBusta, setApriBusta] = useState(false);
  const busta = !originale || apriBusta;

  useEffect(() => {
    if (onGone && q.error instanceof ApiError && (q.error.stale || q.error.status === 404)) onGone(q.error.stale);
  }, [q.error, onGone]);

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

  // What is being read: of a certified mail the original, unless it can't be opened.
  const daStampare = d && (originale && !eml.q.error ? eml.q.data : { ...d, html, attachments: listedAttachments(d, images) });
  const foglio = daStampare && {
    documento: () => printDocument(daStampare, busta && showText, originale && daStampare === eml.q.data ? `${d.from[0]?.address ?? ''}, ${formatFullDate(d.date)}` : undefined),
    titolo: printTitle(daStampare),
  };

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
                {d.from[0]?.name && (headOpen ? <Indirizzo a={d.from[0].address} /> : <span className="addr">&lt;{d.from[0].address}&gt;</span>)}
              </div>
              <div className={`msg-to ${sua ? (soloIo ? 'has-account a-me' : 'has-account') : ''}`} title={headOpen ? undefined : [...d.to, ...d.cc].map((a) => a.address).join(', ')} onClick={mostraIndirizzi}>
                {!soloIo && tr`a ${d.to.map(displayName).join(', ') || tr`(nascosti)`}`}
                {d.cc.length > 0 && <span className="cc"> · cc {d.cc.map(displayName).join(', ')}</span>}
                {sua && !headOpen && <span className="msg-casella"><span className="acct-dot" style={{ background: sua.color }} title={sua.name} /><span className="msg-casella-nome">{sua.email || sua.name}</span></span>}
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
            {(originale ? eml.q.data?.html : d.html) && !(busta && showText) && (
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
            {foglio && <PrintButtons className="desktop-only" {...foglio} />}
            <Pixel d={d} busy={busy} onOra={() => setRemote('pixel')} onPermetti={onPixel} />
            <MessageMenu
              comandi={comandi}
              posticipa={posticipa}
              testo={showText}
              onTesto={busta && d.html && d.text ? setShowText : undefined}
              onEvento={onEvento && (() => onEvento(msgRef))}
              onStampa={foglio ? () => print(foglio.documento(), foglio.titolo) : undefined}
              onPdf={foglio ? () => void exportPdf(foglio.documento(), foglio.titolo) : undefined}
            />
          </div>
          {headOpen && <Dettagli from={d.from} to={d.to} cc={d.cc} bcc={d.bcc} data={formatFullDate(d.date)} casella={sua} />}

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

          {d.saved && (
            <div className="notice" role="status">
              <CloudOff size={16} />
              <span className="grow">{tr`Copia salvata su questo dispositivo: il server non risponde.`}</span>
              <button className="btn" onClick={() => void q.refetch()}>{tr`Riprova`}</button>
            </div>
          )}
          {d.pec && <PecNotice pec={d.pec} busta={apriBusta} onBusta={originale && (() => setApriBusta((x) => !x))} />}
          {originale && <EmlView msgRef={msgRef} a={originale} inside={[]} eml={eml} theme={theme} forceDark={mode === 'dark' && theme === 'light'} paper={mode === 'paper'} onMailto={onMailto} />}

          {busta && d.html && !d.saved && d.remoteContentBlocked > 0 && !d.remoteContentLoaded ? (
            <div className="notice">
              <ImageOff size={16} />
              <span className="grow">
                {d.allowlistSkipped === 'dmarc-fail' && d.senderDomain
                  ? tr`Attenzione: il controllo del mittente (DMARC) per ${d.senderDomain.display} è fallito. Immagini bloccate.`
                  : tr`Contenuti esterni bloccati (${d.remoteContentBlocked}) per proteggere la tua privacy.`}
              </span>
              <button className="btn" title={tr`Mostra le immagini di questo messaggio, senza ricordarlo`} onClick={() => setRemote('load')}>
                {tr`Solo per questa volta`}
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

          {d.code && <Codice codice={d.code} />}
          {d.spam && <SembraSpam motivi={d.spam} onSpam={onSpam} onNotSpam={onNotSpam} />}
          {d.reads && (
            <div className="notice">
              {d.reads.opens ? <Eye size={16} /> : <EyeOff size={16} />}
              <span className="grow">{aperture(d.reads, d.to.length + d.cc.length + d.bcc.length > 1)}</span>
            </div>
          )}

          {d.unsubscribe && !d.saved && <Disiscrivi msgRef={msgRef} come={d.unsubscribe} forged={d.unsubscribeForged} done={!!d.unsubscribedAt} onDone={() => markUnsubscribed(qc, d.accountId, d.from[0]?.address ?? '')} onMailto={onMailto} />}

          {busta && <Attachments permesso={check.isFetching || check.data?.blocked?.length ? permesso : undefined} msgRef={msgRef} subject={d.subject} list={listedAttachments(d, images)} at={(a) => ({ a, inside: [] })} theme={theme} paper={mode === 'paper'} onMailto={onMailto} />}

          {!busta ? null : html && !showText ? (
            <div className={`msg-frame-wrap ${mode === 'paper' ? 'paper' : mode === 'dark' && theme === 'light' ? 'notte' : ''}`}>
              <MessageFrame html={html} css={d.css} mode={mode} designed={d.htmlStyle === 'designed'} themeKey={theme} />
            </div>
          ) : (
            <TextBody text={d.text ?? ''} onMailto={onMailto} />
          )}
        </>
      )}
    </article>
  );
}
