import { AlarmClock, Archive, Bell, Check, CheckCheck, ChevronDown, Eye, EyeOff, Flag, FolderInput, Mail, MailCheck, MailOpen, Newspaper, Paperclip, PenSquare, RefreshCw, Reply, Search, ShieldAlert, ShieldCheck, Star, Trash2, Users, X } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { participants, type ConversationRow } from '../../../shared/threads';
import type { AccountFolders, AccountView, MessageAction, MessageSummary, SwipeAction } from '../../../shared/types';
import { useStretto } from '../hooks';
import { sectionTitle, type Section, type SectionId } from '../smart';
import { formatSnoozeTime } from '../snooze';
import type { Direction } from '../swipe';
import { aperture } from '../aperture';
import { displayName, formatListDate, LINGUA, refKey } from '../util';
import { Avatar } from './Avatar';
import { azioneSpam } from '../spam';
import { MoveMenu } from './MoveMenu';
import { SnoozeMenu } from './SnoozeMenu';
import { SwipeRow } from './SwipeRow';
import { tr, trn } from '../lingua';

interface Props {
  title: string;
  /** Quanti da leggere qui; assente dove non ha senso contarli (Inviati, Bozze). */
  unread?: number;
  unified: boolean;
  isSentLike: boolean;
  accounts: Map<string, AccountView>;
  folders: AccountFolders[] | undefined;
  /** One row per conversation, in the order shown. */
  messages: ConversationRow[];
  /** Posta smart: le stesse righe divise in schede; null = elenco semplice. */
  sections: Section[] | null;
  contactPhotos: boolean;
  loading: boolean;
  fetchingMore: boolean;
  hasMore: boolean;
  /** The next page is already on its way, or the first one isn't the real one yet. */
  busy: boolean;
  /** Accounts whose messages are still on their way. */
  pending: string[];
  errors: { accountId: string; error: string }[];
  listError: string | null;
  openKey: string | null;
  checked: Set<string>;
  query: string;
  /** Avviso sopra l'elenco (per esempio: attiva la verifica in due passaggi). */
  notice?: ReactNode;
  onQuery: (q: string) => void;
  onOpen: (m: MessageSummary) => void;
  onCheck: (m: MessageSummary, on: boolean) => void;
  onCheckAll: (on: boolean) => void;
  onLoadMore: () => void;
  onRefresh: () => void;
  onReadAll: () => void;
  /** Azione sulle righe scelte. */
  onBulk: (action: MessageAction) => void;
  /** Azione su righe precise (pulsanti rapidi e intestazioni delle schede). */
  onRows: (rows: ConversationRow[], action: MessageAction) => void;
  onCompose: () => void;
  lastOpenKey: string | null;
  /** Server-side "unread only" filter for this view. */
  unreadOnly: boolean;
  onUnreadOnly: (on: boolean) => void;
  swipeLeft: SwipeAction;
  swipeRight: SwipeAction;
  swipeRemoves: (m: MessageSummary, dir: Direction) => boolean;
  confirmSwipe: (m: MessageSummary, dir: Direction) => boolean;
  onSwipe: (m: MessageSummary, dir: Direction) => void;
}

/** Quante righe mostra una scheda chiusa: le persone si vedono tutte. */
const SHOWN: Record<SectionId, number> = { person: Infinity, notification: 4, newsletter: 4, seen: Infinity };
const SECTION_ICON: Record<SectionId, ReactNode> = {
  person: <Users size={15} />,
  notification: <Bell size={15} />,
  newsletter: <Newspaper size={15} />,
  seen: <MailOpen size={15} />,
};

export function MessageList(p: Props) {
  const [q, setQ] = useState(p.query);
  const [expanded, setExpanded] = useState<Set<SectionId>>(new Set());
  const sentinel = useRef<HTMLDivElement>(null);
  const stretto = useStretto();
  /** Sul telefono il titolo grande è scorso via: ne compare uno piccolo nella barra. */
  const [scorsa, setScorsa] = useState(false);
  const { hasMore, busy, onLoadMore } = p;
  // Well before the end, so the next page is usually there already. Not when searching: that costs the mail server a lot.
  const ahead = p.query ? 300 : 3000;

  useEffect(() => setQ(p.query), [p.query]);

  useEffect(() => {
    const el = sentinel.current;
    if (!el) return;
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting) && hasMore && !busy) onLoadMore();
    }, { root: el.closest('.rows'), rootMargin: `0px 0px ${ahead}px 0px` });
    io.observe(el);
    return () => io.disconnect();
  }, [hasMore, busy, onLoadMore, ahead]);

  const checkedMsgs = p.messages.filter((m) => p.checked.has(refKey(m)));
  const sameAccount = checkedMsgs.length > 0 && checkedMsgs.every((m) => m.accountId === checkedMsgs[0]!.accountId);
  const spam = sameAccount && checkedMsgs.every((m) => m.folder === checkedMsgs[0]!.folder) ? azioneSpam(p.folders?.find((f) => f.accountId === checkedMsgs[0]!.accountId), checkedMsgs[0]!.folder) : null;
  const anyUnread = checkedMsgs.some((m) => !m.seen);
  const anyUnflagged = checkedMsgs.some((m) => !m.flagged);

  const row = (m: ConversationRow) => {
    const key = refKey(m);
    const acc = p.accounts.get(m.accountId);
    const me = acc?.email.toLowerCase();
    const who = p.isSentLike
      ? tr`A: ${m.to.map(displayName).join(', ') || tr`(nessun destinatario)`}`
      : participants(m.thread, (a) => a.toLowerCase() === me) || displayName(m.from[0]) || tr`(mittente sconosciuto)`;
    // The open message may be any message of the conversation, not just the one on the row.
    const has = (k: string | null) => k !== null && (k === key || m.thread.some((x) => refKey(x) === k));
    const isOpen = has(p.openKey);
    const quick = (e: React.MouseEvent, action: MessageAction) => {
      e.stopPropagation();
      p.onRows([m], action);
    };
    return (
      <SwipeRow
        key={key}
        left={p.swipeLeft}
        right={p.swipeRight}
        seen={m.seen}
        flagged={m.flagged}
        removes={(d) => p.swipeRemoves(m, d)}
        confirm={(d) => p.confirmSwipe(m, d)}
        onSwipe={(d) => p.onSwipe(m, d)}
        className={`row ${m.seen ? '' : 'unread'} ${isOpen ? 'selected' : ''} ${has(p.lastOpenKey) && !isOpen ? 'recent' : ''} ${p.checked.has(key) ? 'checked' : ''} ${p.unreadOnly && m.seen ? 'read-in-filter' : ''}`}
        onClick={(e) => {
          if (e.metaKey || e.ctrlKey) p.onCheck(m, !p.checked.has(key));
          else p.onOpen(m);
        }}
      >
        <label className="row-check" title={tr`Scegli`} onClick={(e) => e.stopPropagation()}>
          <input type="checkbox" checked={p.checked.has(key)} onChange={(e) => p.onCheck(m, e.target.checked)} aria-label={tr`Scegli`} />
          <Avatar address={p.isSentLike ? m.to[0] : m.from[0]} photos={p.contactPhotos} />
          <span className="row-tick">
            <Check size={18} />
          </span>
        </label>
        <div className="row-main">
          <div className="row-top">
            <span className="row-from">
              {m.draft && <span style={{ color: 'var(--danger)', fontWeight: 600 }}>{tr`Bozza`} </span>}
              {who}
              {m.thread.length > 1 && <span className="row-count">{m.thread.length}</span>}
            </span>
            {m.reads && (
              <span className="ind" title={aperture(m.reads, m.to.length > 1)} style={m.reads.opens ? { color: 'var(--accent)' } : undefined}>
                {m.reads.opens ? <Eye size={13} /> : <EyeOff size={13} />}
              </span>
            )}
            {m.answered && <Reply size={13} className="ind" />}
            {m.hasAttachments && <Paperclip size={13} className="ind" />}
            {m.flagged && <Star size={13} className="flag" fill="currentColor" />}
            {m.snoozedUntil ? (
              <span className="row-date snoozed" title={tr`Posticipato a ${new Date(m.snoozedUntil).toLocaleString(LINGUA)}`}>
                <AlarmClock size={12} /> {formatSnoozeTime(m.snoozedUntil)}
              </span>
            ) : (
              <span className="row-date">{formatListDate(m.date)}</span>
            )}
          </div>
          <div className="row-subject">
            {m.spam && <b className="row-spam" title={m.spam.join(' ')}>{tr`Sembra spam`}</b>}
            <span>{m.subject || tr`(senza oggetto)`}</span>
            {p.unified && acc && <i className="acct-dot" style={{ background: acc.color }} title={acc.name} />}
          </div>
          {m.snippet && <div className="row-snippet">{m.snippet}</div>}
        </div>
        <div className="row-quick desktop-only">
          <button className="icon-btn" title={m.seen ? tr`Segna da leggere` : tr`Segna letto`} onClick={(e) => quick(e, { type: 'seen', value: !m.seen })}>
            {m.seen ? <Mail size={15} /> : <MailOpen size={15} />}
          </button>
          <button className="icon-btn" title={tr`Archivia`} onClick={(e) => quick(e, { type: 'archive' })}>
            <Archive size={15} />
          </button>
          <button
            className="icon-btn"
            title={tr`Elimina`}
            onClick={(e) => quick(e, { type: 'delete' })}
          >
            <Trash2 size={15} />
          </button>
        </div>
      </SwipeRow>
    );
  };

  const cerca = (
    <form
      className="search"
      onSubmit={(e) => {
        e.preventDefault();
        p.onQuery(q.trim());
      }}
    >
      <Search size={16} />
      <input
        className="input"
        type="search"
        enterKeyHint="search"
        placeholder={p.unified ? tr`Cerca in tutte le caselle` : tr`Cerca in questa cartella`}
        aria-label={tr`Cerca`}
        value={q}
        onChange={(e) => {
          setQ(e.target.value);
          if (!e.target.value) p.onQuery('');
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            setQ('');
            p.onQuery('');
          }
        }}
      />
    </form>
  );

  return (
    <section className="pane list">
      <div className={`list-header ${stretto && scorsa ? 'scorsa' : ''}`}>
        <div className="list-title">
          <h1 aria-hidden={stretto}>{p.title}</h1>
          <button className={`chip ${p.unreadOnly ? 'on' : ''}`} aria-pressed={p.unreadOnly} onClick={() => p.onUnreadOnly(!p.unreadOnly)}>
            {tr`Da leggere`}
          </button>
          <div className="gruppo">
            <button className="icon-btn" onClick={p.onReadAll} title={tr`Segna tutto come letto`}>
              <CheckCheck size={18} />
            </button>
            <button className="icon-btn" onClick={p.onRefresh} title={tr`Aggiorna`}>
              <RefreshCw size={17} />
            </button>
          </div>
        </div>
        {!stretto && cerca}
      </div>

      {checkedMsgs.length > 0 && (
        <div className="bulk-bar vetro">
          <input type="checkbox" checked={checkedMsgs.length === p.messages.length} onChange={(e) => p.onCheckAll(e.target.checked)} title={tr`Scegli tutti`} />
          <span className="count">
            {checkedMsgs.length === 1 ? trn`${<b>1</b>} scelto` : trn`${<b>{checkedMsgs.length}</b>} scelti`}
          </span>
          <button className="icon-btn" title={anyUnread ? tr`Segna letti` : tr`Segna da leggere`} onClick={() => p.onBulk({ type: 'seen', value: anyUnread })}>
            {anyUnread ? <MailOpen size={16} /> : <Mail size={16} />}
          </button>
          <button className="icon-btn" title={anyUnflagged ? tr`Segna importanti` : tr`Togli importanti`} onClick={() => p.onBulk({ type: 'flagged', value: anyUnflagged })}>
            <Flag size={16} />
          </button>
          <button className="icon-btn" title={tr`Archivia`} onClick={() => p.onBulk({ type: 'archive' })}>
            <Archive size={16} />
          </button>
          <SnoozeMenu iconSize={16} title={tr`Posticipa`} onSnooze={(until) => p.onBulk({ type: 'snooze', until: until.toISOString() })} />
          <MoveMenu
            disabled={!sameAccount}
            account={sameAccount ? p.folders?.find((f) => f.accountId === checkedMsgs[0]!.accountId) : undefined}
            exclude={checkedMsgs[0]?.folder}
            onMove={(destination) => p.onBulk({ type: 'move', destination })}
            icon={<FolderInput size={16} />}
          />
          {spam && (
            <button className="icon-btn" title={spam.spam ? tr`È spam` : tr`Non è spam`} onClick={() => p.onBulk(spam.action)}>
              {spam.spam ? <ShieldAlert size={16} /> : <ShieldCheck size={16} />}
            </button>
          )}
          <button className="icon-btn" title={tr`Elimina`} onClick={() => p.onBulk({ type: 'delete' })}>
            <Trash2 size={16} />
          </button>
          <button className="icon-btn" title={tr`Annulla la scelta`} onClick={() => p.onCheckAll(false)}>
            <X size={16} />
          </button>
        </div>
      )}

      <div className="rows" onScroll={stretto ? (e) => setScorsa(e.currentTarget.scrollTop > 46) : undefined}>
        {stretto && (
          <div className="titolone">
            <h1>{p.title}</h1>
            {p.unread !== undefined && <p>{p.unread ? tr`${p.unread} da leggere` : tr`Niente da leggere`}</p>}
          </div>
        )}
        {stretto && cerca}
        {p.notice}
        {p.listError && <div className="banner error">{p.listError}</div>}
        {p.errors.map((e) => (
          <div className="banner error" key={e.accountId}>
            {p.accounts.get(e.accountId)?.name ?? tr`Casella`}: {e.error}
          </div>
        ))}
        {p.pending.length > 0 && !p.listError && (
          <div className="pending-accounts" role="status">
            <div className="spinner" /> {tr`In arrivo: ${p.pending.map((id) => p.accounts.get(id)?.name ?? tr`Casella`).join(', ')}`}
          </div>
        )}
        {p.loading && (
          <div className="center" style={{ height: 120 }}>
            <div className="spinner" />
          </div>
        )}
        {!p.loading && p.messages.length === 0 && !p.listError && (
          <div className="center muted" style={{ height: 200 }}>
            <div>
              <MailCheck size={30} style={{ opacity: 0.5 }} />
              <div style={{ marginTop: 6 }}>
                {p.query ? tr`Nessun messaggio trovato.` : p.unreadOnly ? tr`Hai letto tutto.` : tr`Qui non c’è niente.`}
              </div>
            </div>
          </div>
        )}
        {p.sections
          ? p.sections.map((s) => {
              const all = expanded.has(s.id) || s.rows.length <= SHOWN[s.id] + 1;
              const shown = all ? s.rows : s.rows.slice(0, SHOWN[s.id]);
              return (
                <section className={`card ${s.id}`} key={s.id} aria-label={sectionTitle(s.id)}>
                  <div className="card-head">
                    <span className="card-icon">{SECTION_ICON[s.id]}</span>
                    <h2>{sectionTitle(s.id)}</h2>
                    {s.id !== 'seen' && (
                      <>
                        <span className="card-count">{s.rows.length}</span>
                        <span className="grow" />
                        <button className="icon-btn" title={tr`Segna tutti letti`} onClick={() => p.onRows(s.rows, { type: 'seen', value: true })}>
                          <MailCheck size={15} />
                        </button>
                        <button className="icon-btn" title={tr`Archivia tutti`} onClick={() => p.onRows(s.rows, { type: 'archive' })}>
                          <Archive size={15} />
                        </button>
                      </>
                    )}
                  </div>
                  {shown.map(row)}
                  {!all && (
                    <button className="card-more" onClick={() => setExpanded((x) => new Set(x).add(s.id))}>
                      <ChevronDown size={14} /> {tr`Mostra altri ${s.rows.length - shown.length}`}
                    </button>
                  )}
                </section>
              );
            })
          : p.messages.length > 0 && <section className="card plain">{p.messages.map(row)}</section>}
        <div ref={sentinel} className="list-footer">
          {p.fetchingMore && <div className="spinner" />}
          {!p.fetchingMore && p.hasMore && (
            <button className="btn ghost" onClick={p.onLoadMore}>
              {tr`Mostra altri`}
            </button>
          )}
        </div>
      </div>
      <button className="fab mobile-only" title={tr`Scrivi`} onClick={p.onCompose}>
        <PenSquare size={22} />
      </button>
    </section>
  );
}
