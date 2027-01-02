import {
  AlarmClock,
  Archive,
  Bell,
  CalendarDays,
  Check,
  CheckCheck,
  ChevronDown,
  Eye,
  EyeOff,
  FolderInput,
  Mail,
  MailCheck,
  MailOpen,
  Menu,
  Newspaper,
  Paperclip,
  PenSquare,
  RefreshCw,
  Reply,
  Search,
  ShieldAlert,
  ShieldCheck,
  Star,
  Trash2,
  User,
  Users,
  X,
} from 'lucide-react';
import { ColumnsButton } from '../../appearance/components/ColumnsButton';
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { participants, type ConversationRow } from '../../../../shared/threads';
import type { AccountFolders, AccountView, MessageAction, MessageSummary, SwipeAction } from '../../../../shared/types';
import { useNarrow } from '../../core/hooks';
import { sectionTitle, type Section, type SectionId } from '../smart';
import { Away } from '../../offline/components/Away';
import { formatSnoozeTime } from '../snooze';
import type { Direction } from '../swipe';
import { useArrivals } from '../arrivals';
import { openingsText } from '../../writing/openings';
import { displayName, formatListDate, LANGUAGE, refKey } from '../../core/util';
import { Avatar } from './Avatar';
import { LogoMono } from '../../mailboxes/components/Logo';
import { spamAction } from '../../sorting/spam';
import { MoveMenu } from './MoveMenu';
import { SnoozeMenu } from './SnoozeMenu';
import { SearchBox } from './SearchBox';
import { datesReversed, datesSwapped } from '../filters';
import { SwipeRow } from './SwipeRow';
import { CURRENT_LANGUAGE, tr, trn } from '../../core/language';

interface Props {
  /** Which list it is. */
  view: string;
  title: string;
  /** On a phone the title is just the folder: the mailbox is on the line below. */
  folderTitle: string;
  accountTitle: string;
  /** Opens accounts and folders, on the left. */
  onMenu: () => void;
  /** Starred messages still unread, with a shortcut on the phone, where the menu is closed. */
  starredUnread: number;
  onStarred: () => void;
  /** Present in the starred list: the rules that fill it. */
  onStarRules?: () => void;
  onCalendar: () => void;
  /** Smart mail only splits the inbox: elsewhere it isn't offered. */
  smartPossible: boolean;
  smartOn: boolean;
  onSmart: (on: boolean) => void;
  /** How many unread here; absent where counting makes no sense (Sent, Drafts). */
  unread?: number;
  unified: boolean;
  isSentLike: boolean;
  accounts: Map<string, AccountView>;
  folders: AccountFolders[] | undefined;
  /** One row per conversation, in the order shown. */
  messages: ConversationRow[];
  /** Smart mail: the same rows divided into cards; null = plain list. */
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
  onQuery: (q: string) => void;
  onOpen: (m: MessageSummary) => void;
  onCheck: (m: MessageSummary, on: boolean) => void;
  onCheckAll: (on: boolean) => void;
  onLoadMore: () => void;
  onRefresh: () => void;
  onReadAll: () => void;
  /** Action on the chosen rows. */
  onBulk: (action: MessageAction) => void;
  /** Action on specific rows (quick buttons and card headers). */
  onRows: (rows: ConversationRow[], action: MessageAction) => void;
  onCompose: () => void;
  lastOpenKey: string | null;
  /** Server-side "unread only" filter for this view. */
  unreadOnly: boolean;
  onUnreadOnly: (on: boolean) => void;
  swipeLeft: SwipeAction;
  swipeRight: SwipeAction;
  swipeRemoves: (m: MessageSummary, dir: Direction) => boolean;
  confirmSwipe: (m: MessageSummary, dir: Direction) => Promise<boolean>;
  onSwipe: (m: MessageSummary, dir: Direction) => void;
}

/** How many rows a closed card shows: people are all shown. */
const SHOWN: Record<SectionId, number> = { person: Infinity, notification: 4, newsletter: 4, seen: Infinity };
const SECTION_ICON: Record<SectionId, ReactNode> = {
  person: <Users size={15} />,
  notification: <Bell size={15} />,
  newsletter: <Newspaper size={15} />,
  seen: <MailOpen size={15} />,
};

export function MessageList(p: Props) {
  const [expanded, setExpanded] = useState<Set<SectionId>>(new Set());
  const sentinel = useRef<HTMLDivElement>(null);
  const listing = useRef<HTMLDivElement>(null);
  const keys = useMemo(() => p.messages.map(refKey), [p.messages]);
  useArrivals(listing, p.view, keys);
  const narrow = useNarrow();
  const [searchOpen, setSearchOpen] = useState(false);
  const [views, setViews] = useState(false);
  const seenRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!views) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !seenRef.current?.contains(e.target as Node))
        setViews(false);
    };
    document.addEventListener('mousedown', close);
    document.addEventListener('keydown', close);
    return () => {
      document.removeEventListener('mousedown', close);
      document.removeEventListener('keydown', close);
    };
  }, [views]);
  const view = (perform: () => void) => () => {
    setViews(false);
    perform();
  };
  const { hasMore, busy, onLoadMore } = p;
  // Well before the end, so the next page is usually there already. Not when searching: that costs the mail server a lot.
  const ahead = p.query ? 300 : 6000;

  useEffect(() => {
    const el = sentinel.current;
    if (!el) return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && hasMore && !busy) onLoadMore();
      },
      { root: el.closest('.rows'), rootMargin: `0px 0px ${ahead}px 0px` },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [hasMore, busy, onLoadMore, ahead]);

  const checkedMsgs = p.messages.filter((m) => p.checked.has(refKey(m)));
  const sameAccount = checkedMsgs.length > 0 && checkedMsgs.every((m) => m.accountId === checkedMsgs[0]!.accountId);
  const spam =
    sameAccount && checkedMsgs.every((m) => m.folder === checkedMsgs[0]!.folder)
      ? spamAction(
          p.folders?.find((f) => f.accountId === checkedMsgs[0]!.accountId),
          checkedMsgs[0]!.folder,
        )
      : null;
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
        row={key}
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
          <input
            type="checkbox"
            checked={p.checked.has(key)}
            onChange={(e) => p.onCheck(m, e.target.checked)}
            aria-label={tr`Scegli`}
          />
          <Avatar address={p.isSentLike ? m.to[0] : m.from[0]} photos={p.contactPhotos} />
          <span className="row-tick">
            <Check size={18} />
          </span>
        </label>
        <div className="row-main">
          <div className="row-top">
            <span className="row-from">
              {acc && !p.unified && <i className="acct-barra" style={{ background: acc.color }} title={acc.name} />}
              {m.draft && <span style={{ color: 'var(--danger)', fontWeight: 600 }}>{tr`Bozza`} </span>}
              {who}
              {m.thread.length > 1 && <span className="row-count">{m.thread.length}</span>}
            </span>
            {m.reads && (
              <span
                className="ind"
                title={openingsText(m.reads, m.to.length > 1)}
                style={m.reads.opens ? { color: 'var(--accent)' } : undefined}
              >
                {m.reads.opens ? <Eye size={13} /> : <EyeOff size={13} />}
              </span>
            )}
            {m.answered && (
              <span className="ind" title={tr`Hai risposto`}>
                <Reply size={13} />
              </span>
            )}
            {m.hasAttachments && (
              <span className="ind" title={tr`Con allegati`}>
                <Paperclip size={13} />
              </span>
            )}
            {m.flagged && (
              <span className="flag" title={tr`Contrassegnato`}>
                <Star size={13} fill="currentColor" />
              </span>
            )}
            {m.snoozedUntil ? (
              <span
                className="row-date snoozed"
                title={tr`Posticipato a ${new Date(m.snoozedUntil).toLocaleString(LANGUAGE)}`}
              >
                <AlarmClock size={12} /> {formatSnoozeTime(m.snoozedUntil)}
              </span>
            ) : (
              <span className="row-date">{formatListDate(m.date)}</span>
            )}
          </div>
          <div className="row-subject">
            {m.spam && <b className="row-spam" title={m.spam.join(' ')}>{tr`Sembra spam`}</b>}
            <span>{m.subject || tr`(senza oggetto)`}</span>
            {acc && p.unified && (
              <span
                className="acct-logo"
                style={{ color: acc.color }}
                title={acc.name}
                role="img"
                aria-label={acc.name}
              >
                <LogoMono account={acc} />
              </span>
            )}
          </div>
          {m.snippet && <div className="row-snippet">{m.snippet}</div>}
        </div>
        <div className="row-quick desktop-only">
          <button
            className="icon-btn"
            title={m.flagged ? tr`Togli il contrassegno` : tr`Contrassegna`}
            onClick={(e) => quick(e, { type: 'flagged', value: !m.flagged })}
          >
            <Star size={15} fill={m.flagged ? 'currentColor' : 'none'} />
          </button>
          <button
            className="icon-btn"
            title={m.seen ? tr`Segna da leggere` : tr`Segna letto`}
            onClick={(e) => quick(e, { type: 'seen', value: !m.seen })}
          >
            {m.seen ? <Mail size={15} /> : <MailOpen size={15} />}
          </button>
          <button className="icon-btn" title={tr`Archivia`} onClick={(e) => quick(e, { type: 'archive' })}>
            <Archive size={15} />
          </button>
          <button className="icon-btn" title={tr`Elimina`} onClick={(e) => quick(e, { type: 'delete' })}>
            <Trash2 size={15} />
          </button>
        </div>
      </SwipeRow>
    );
  };

  // Search results are never split into groups: there the choice would change nothing on screen.
  const smartOffered = p.smartPossible && !p.query;
  const reversed = datesReversed(p.query);
  const search = (
    <SearchBox
      query={p.query}
      onQuery={p.onQuery}
      placeholder={p.unified ? tr`Cerca in tutte le caselle` : tr`Cerca in questa cartella`}
      mailboxes={p.unified ? [...p.accounts.values()] : []}
      screen={narrow}
      onClose={() => setSearchOpen(false)}
    />
  );

  return (
    <section className="pane list">
      <div className="list-header">
        {narrow ? (
          <div className="testata">
            <button
              className="icon-btn"
              onClick={p.onMenu}
              title={tr`Account e cartelle`}
              aria-label={tr`Account e cartelle`}
            >
              <Menu size={25} />
            </button>
            <div className="menu-wrap" ref={seenRef}>
              <button
                className="testata-titolo"
                aria-haspopup="menu"
                aria-expanded={views}
                onClick={() => setViews(!views)}
              >
                <h1>
                  <span>{p.folderTitle}</span> <ChevronDown size={18} />
                </h1>
                <small>
                  {p.unreadOnly
                    ? tr`Da leggere`
                    : p.sections
                      ? tr`Posta smart`
                      : p.smartPossible
                        ? tr`Elenco semplice`
                        : tr`Tutti i messaggi`}
                </small>
              </button>
              {views && (
                <div className="menu">
                  <button
                    onClick={view(
                      () => (p.unreadOnly && p.onUnreadOnly(false), smartOffered && p.smartOn && p.onSmart(false)),
                    )}
                  >
                    <Mail size={19} />{' '}
                    <span className="grow">{p.smartPossible ? tr`Elenco semplice` : tr`Tutti i messaggi`}</span>{' '}
                    {!p.unreadOnly && !(smartOffered && p.smartOn) && <Check size={18} />}
                  </button>
                  {smartOffered && (
                    <button
                      onClick={view(() => (p.unreadOnly && p.onUnreadOnly(false), !p.smartOn && p.onSmart(true)))}
                    >
                      <Users size={19} /> <span className="grow">{tr`Posta smart`}</span>{' '}
                      {!p.unreadOnly && p.smartOn && <Check size={18} />}
                    </button>
                  )}
                  <button onClick={view(() => p.onUnreadOnly(!p.unreadOnly))}>
                    <MailOpen size={19} /> <span className="grow">{tr`Da leggere`}</span>{' '}
                    {p.unreadOnly && <Check size={18} />}
                  </button>
                  <button onClick={view(p.onRefresh)}>
                    <RefreshCw size={19} /> {tr`Aggiorna`}
                  </button>
                </div>
              )}
            </div>
            {p.starredUnread > 0 && (
              <button
                className="icon-btn stelle-nuove"
                title={tr`Contrassegnate da leggere: ${p.starredUnread}`}
                aria-label={tr`Contrassegnate da leggere: ${p.starredUnread}`}
                onClick={p.onStarred}
              >
                <Star size={22} />
                <b>{p.starredUnread > 99 ? '99+' : p.starredUnread}</b>
              </button>
            )}
            <button
              className={`icon-btn ${searchOpen || p.query ? 'active' : ''}`}
              title={tr`Cerca`}
              aria-label={tr`Cerca`}
              aria-expanded={searchOpen || !!p.query}
              onClick={() => {
                if (p.query) p.onQuery('');
                setSearchOpen(!(searchOpen || p.query));
              }}
            >
              {searchOpen || p.query ? <X size={24} /> : <Search size={24} />}
            </button>
            <button className="icon-btn" title={tr`Calendario`} aria-label={tr`Calendario`} onClick={p.onCalendar}>
              <CalendarDays size={24} />
            </button>
          </div>
        ) : (
          <div className="list-title">
            <h1>{p.title}</h1>
            <button
              className={`chip ${p.unreadOnly ? 'on' : ''}`}
              aria-pressed={p.unreadOnly}
              onClick={() => p.onUnreadOnly(!p.unreadOnly)}
            >
              {tr`Da leggere`}
            </button>
            <div className="gruppo">
              <button className="icon-btn" onClick={p.onReadAll} title={tr`Segna tutto come letto`}>
                <CheckCheck size={18} />
              </button>
              <button className="icon-btn" onClick={p.onRefresh} title={tr`Aggiorna`}>
                <RefreshCw size={17} />
              </button>
              <ColumnsButton />
            </div>
          </div>
        )}
        {(!narrow || searchOpen || p.query) && search}
      </div>

      {checkedMsgs.length > 0 && (
        <div className="bulk-bar vetro">
          <input
            type="checkbox"
            checked={checkedMsgs.length === p.messages.length}
            onChange={(e) => p.onCheckAll(e.target.checked)}
            title={tr`Scegli tutti`}
          />
          <span className="count">
            {checkedMsgs.length === 1 ? trn`${(<b>1</b>)} scelto` : trn`${(<b>{checkedMsgs.length}</b>)} scelti`}
          </span>
          <button
            className="icon-btn"
            title={anyUnread ? tr`Segna letti` : tr`Segna da leggere`}
            onClick={() => p.onBulk({ type: 'seen', value: anyUnread })}
          >
            {anyUnread ? <MailOpen size={16} /> : <Mail size={16} />}
          </button>
          <button
            className="icon-btn"
            title={anyUnflagged ? tr`Contrassegna` : tr`Togli il contrassegno`}
            onClick={() => p.onBulk({ type: 'flagged', value: anyUnflagged })}
          >
            <Star size={16} />
          </button>
          <button className="icon-btn" title={tr`Archivia`} onClick={() => p.onBulk({ type: 'archive' })}>
            <Archive size={16} />
          </button>
          <SnoozeMenu
            iconSize={16}
            title={tr`Posticipa`}
            onSnooze={(until) => p.onBulk({ type: 'snooze', until: until.toISOString() })}
          />
          <MoveMenu
            disabled={!sameAccount}
            account={sameAccount ? p.folders?.find((f) => f.accountId === checkedMsgs[0]!.accountId) : undefined}
            exclude={checkedMsgs[0]?.folder}
            onMove={(destination) => p.onBulk({ type: 'move', destination })}
            icon={<FolderInput size={16} />}
          />
          {spam && (
            <button
              className="icon-btn"
              title={spam.spam ? tr`È spam` : tr`Non è spam`}
              onClick={() => p.onBulk(spam.action)}
            >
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

      <div className="rows" ref={listing}>
        {narrow && (
          <div className="riga-account">
            <button className="riga-apri" onClick={p.onMenu}>
              <User size={25} />
              <span className="grow">{p.accountTitle}</span>
              {!!p.unread && <span className="count">{tr`${p.unread} da leggere`}</span>}
            </button>
            {/* Next to what it empties. It's easy to touch by mistake: it asks first. */}
            {!p.isSentLike && p.unread !== 0 && (
              <button
                className="icon-btn"
                title={tr`Segna tutto come letto`}
                aria-label={tr`Segna tutto come letto`}
                onClick={p.onReadAll}
              >
                <CheckCheck size={20} />
              </button>
            )}
          </div>
        )}
        {p.onStarRules && (
          <button className="btn ghost regole-apri" onClick={p.onStarRules}>
            <Star size={15} /> {tr`Contrassegna da sola le mail con certe parole`}
          </button>
        )}
        <Away />
        {p.listError && <div className="banner error">{p.listError}</div>}
        {p.errors.map((e) => (
          <div className="banner error" key={e.accountId}>
            {p.accounts.get(e.accountId)?.name ?? tr`Casella`}: {e.error}
          </div>
        ))}
        {p.pending.length > 0 && !p.listError && (
          <div className="pending-accounts" role="status">
            <div className="spinner" />{' '}
            {tr`In arrivo: ${p.pending.map((id) => p.accounts.get(id)?.name ?? tr`Casella`).join(', ')}`}
          </div>
        )}
        {p.query && !p.listError && (p.loading || p.pending.length > 0) && (
          <div className="sta-cercando" role="status">
            {!p.pending.length && <div className="spinner" />} {tr`Sto cercando…`}
          </div>
        )}
        {p.loading && !p.query && (
          <div className="center" style={{ height: 120 }}>
            <div className="spinner" />
          </div>
        )}
        {!p.loading && p.messages.length === 0 && !p.listError && !(p.query && p.pending.length > 0) && (
          <div className="center muted" style={{ height: 200 }}>
            <div>
              <MailCheck size={30} style={{ opacity: 0.5 }} />
              <div style={{ marginTop: 6 }}>
                {reversed
                  ? tr`Le date sono invertite: il primo giorno viene dopo l’ultimo.`
                  : p.query
                    ? tr`Nessun messaggio trovato.`
                    : p.unreadOnly
                      ? tr`Hai letto tutto.`
                      : tr`Qui non c’è niente.`}
              </div>
              {reversed && (
                <button
                  className="btn"
                  style={{ marginTop: 12 }}
                  onClick={() => p.onQuery(datesSwapped(p.query, CURRENT_LANGUAGE))}
                >{tr`Scambia le date`}</button>
              )}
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
                        <button
                          className="icon-btn"
                          title={tr`Segna tutti letti`}
                          onClick={() => p.onRows(s.rows, { type: 'seen', value: true })}
                        >
                          <MailCheck size={15} />
                        </button>
                        <button
                          className="icon-btn"
                          title={tr`Archivia tutti`}
                          onClick={() => p.onRows(s.rows, { type: 'archive' })}
                        >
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
