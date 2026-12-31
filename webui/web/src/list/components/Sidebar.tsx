import { useAway } from '../../answers/away';
import { useAwaited } from '../../answers/waiting';
import { fromScreen } from '../../appearance/uiSize';
import { usePlace } from '../../appearance/menuPlace';
import {
  FileText,
  AlarmClock,
  Archive,
  CalendarDays,
  CheckCheck,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Clock,
  Eye,
  Hourglass,
  TreePalm,
  File,
  Folder,
  Inbox,
  LogOut,
  MailX,
  Palette,
  PenSquare,
  Send,
  Settings,
  Shapes,
  Plus,
  ShieldAlert,
  Star,
  Trash2,
  UserCog,
  Layers,
} from 'lucide-react';
import { useEffect, useState, type CSSProperties, type MouseEvent as ReactMouse, type ReactNode } from 'react';
import type {
  AccentColor,
  AccountFolders,
  AccountView,
  FolderView,
  SpecialUse,
  TopicsResponse,
} from '../../../../shared/types';
import type { MailboxSel } from '../../core/api';
import { tr } from '../../core/language';
import { DRAFTS, categoryFolder, TRASH, SENT, SPAM, STARS } from '../../core/routing';
import { CategoryIcon, visible } from '../../sorting/components/Topics';
import { useNarrow } from '../../core/hooks';
import { ColorChoice, Marker } from '../../appearance/components/AccentColor';
import { LogoMono } from '../../mailboxes/components/Logo';

const SPECIAL_ICON: Record<SpecialUse, ReactNode> = {
  inbox: <Inbox size={16} />,
  sent: <Send size={16} />,
  drafts: <File size={16} />,
  trash: <Trash2 size={16} />,
  archive: <Archive size={16} />,
  junk: <ShieldAlert size={16} />,
  all: <Layers size={16} />,
  flagged: <Star size={16} />,
  snoozed: <AlarmClock size={16} />,
};
/** Italian name of special folders, whatever the server calls them. */
export const FOLDER_LABEL: Partial<Record<SpecialUse, string>> = {
  inbox: tr`Posta in arrivo`,
  sent: tr`Inviati`,
  drafts: tr`Bozze`,
  trash: tr`Cestino`,
  archive: tr`Archivio`,
  junk: tr`Spam`,
  snoozed: tr`Posticipati`,
  flagged: tr`Contrassegnate`,
};
const SPECIAL_ORDER: SpecialUse[] = ['inbox', 'snoozed', 'drafts', 'sent', 'archive', 'junk', 'trash'];

function sortFolders(folders: FolderView[]): FolderView[] {
  const rank = (f: FolderView) => {
    const i = f.specialUse ? SPECIAL_ORDER.indexOf(f.specialUse) : -1;
    return i === -1 ? 100 : i;
  };
  return [...folders].sort((a, b) => rank(a) - rank(b) || a.path.localeCompare(b.path));
}

/** Italian name, unless another folder is already called that: two identical ones couldn't be told apart. */
export function folderName(f: FolderView, all: FolderView[]): string {
  const label = f.specialUse && FOLDER_LABEL[f.specialUse];
  return label && !all.some((o) => o !== f && !o.specialUse && o.name.toLowerCase() === label.toLowerCase())
    ? label
    : f.name;
}

function depth(f: FolderView): number {
  if (!f.parentPath || !f.delimiter) return 0;
  return f.parentPath.split(f.delimiter).length;
}

interface Props {
  accounts: AccountView[];
  folders: AccountFolders[] | undefined;
  /** Starred messages still unread. */
  starredUnread: number;
  /** The categories the mail is divided into; `onTopics` opens where they are changed. */
  topics?: TopicsResponse;
  onTopics?: () => void;
  sel: MailboxSel;
  onSelect: (sel: MailboxSel) => void;
  /** The calendar is being viewed: no folder is the open one. */
  calendar: boolean;
  onCalendar: () => void;
  onSubscriptions: () => void;
  /** Messages sent with the reading pixel. */
  onOpenings: () => void;
  /** Messages waiting for an answer, and the automatic one: here only when there are any. */
  onAwaited: () => void;
  onAway: () => void;
  onReadAll: (sel: MailboxSel) => void;
  onCompose: () => void;
  onAccounts: () => void;
  onSettings: () => void;
  accent: AccentColor;
  onAccent: (c: AccentColor) => void;
  /** Messages in the outbox; the entry only appears if there are any. */
  outbox: { count: number; failed: boolean };
  onOutbox: () => void;
  onLogout: () => void;
  userLabel: string;
}

const CLOSED = 'posta-caselle-chiuse';
/** Mailboxes opened or closed by hand on this device. */
export function closedMailboxes(): Record<string, boolean> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(CLOSED) ?? '{}');
    return v && typeof v === 'object'
      ? Object.fromEntries(Object.entries(v).filter((x): x is [string, boolean] => typeof x[1] === 'boolean'))
      : {};
  } catch {
    return {};
  }
}

/** Among the closed mailboxes, for the categories: no mailbox has this id. */
const CATEGORIES = '\\Topics';

export function Sidebar({
  accounts,
  folders,
  starredUnread,
  topics,
  onTopics,
  sel,
  onSelect,
  calendar,
  onCalendar,
  onSubscriptions,
  onOpenings,
  onAwaited,
  onAway,
  onReadAll,
  onCompose,
  onAccounts,
  onSettings,
  accent,
  onAccent,
  outbox,
  onOutbox,
  onLogout,
  userLabel,
}: Props) {
  const [tints, setTints] = useState(false);
  const waiting = useAwaited().data ?? [];
  const late = waiting.filter((w) => w.late).length;
  const away = !!useAway().data?.active.length;
  const narrow = useNarrow();
  const [collapsed, setCollapsed] = useState(closedMailboxes);
  useEffect(() => localStorage.setItem(CLOSED, JSON.stringify(collapsed)), [collapsed]);
  const [rail, setRail] = useState(() => localStorage.getItem('navRail') === '1');
  useEffect(() => localStorage.setItem('navRail', rail ? '1' : '0'), [rail]);
  /** Right click (or long press) on a folder. */
  const [menu, setMenu] = useState<{ x: number; y: number; sel: MailboxSel } | null>(null);
  const openMenu = (e: ReactMouse, sel: MailboxSel) => {
    e.preventDefault();
    e.stopPropagation();
    setMenu({
      x: Math.min(fromScreen(e.clientX), fromScreen(window.innerWidth) - 230),
      y: Math.min(fromScreen(e.clientY), fromScreen(window.innerHeight) - 60),
      sel,
    });
  };
  useEffect(() => {
    if (!menu) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !(e.target as Element | null)?.closest?.('.folder-menu'))
        setMenu(null);
    };
    const kinds = ['mousedown', 'touchstart', 'keydown', 'scroll', 'resize', 'blur'];
    for (const k of kinds) window.addEventListener(k, close, true);
    return () => kinds.forEach((k) => window.removeEventListener(k, close, true));
  }, [menu]);
  const spamUnread = (folders ?? []).reduce(
    (sum, a) => sum + (a.folders.find((f) => f.specialUse === 'junk')?.unread ?? 0),
    0,
  );
  /** Lists made of several folders. With a single mailbox only the starred ones say something its own folders don't. */
  const uniqueFolders: [string, ReactNode, string, number][] = [
    [STARS, <Star size={16} />, tr`Contrassegnate`, starredUnread],
    [SENT, <Send size={16} />, tr`Tutti gli inviati`, 0],
    [DRAFTS, <FileText size={16} />, tr`Tutte le bozze`, 0],
    [SPAM, <ShieldAlert size={16} />, tr`Tutto lo spam`, spamUnread],
    [TRASH, <Trash2 size={16} />, tr`Tutto il cestino`, 0],
  ];
  if (accounts.length < 2) uniqueFolders.length = accounts.length;
  const place = usePlace();
  const totalUnread = (folders ?? []).reduce(
    (sum, a) => sum + (a.folders.find((f) => f.specialUse === 'inbox')?.unread ?? 0),
    0,
  );

  const general = (
    <div className="nav-gruppo generali">
      {accounts.length > 1 && (
        <button
          className={`nav-item ${!calendar && sel.accountId === null && sel.folder === 'INBOX' ? 'active' : ''} ${totalUnread ? 'unread' : ''}`}
          onClick={() => onSelect({ accountId: null, folder: 'INBOX' })}
          onContextMenu={(e) => openMenu(e, { accountId: null, folder: 'INBOX' })}
          title={tr`Tutte le caselle`}
        >
          <Layers size={16} />
          <span className="name">{tr`Tutte le caselle`}</span>
          {totalUnread > 0 && <span className="count">{totalUnread}</span>}
        </button>
      )}
      {uniqueFolders.map(([folder, icon, name, howMany]) => (
        <button
          key={folder}
          className={`nav-item ${!calendar && sel.accountId === null && sel.folder === folder ? 'active' : ''} ${howMany ? 'unread' : ''} ${folder === STARS ? 'stelle' : ''}`}
          onClick={() => onSelect({ accountId: null, folder })}
          onContextMenu={(e) => openMenu(e, { accountId: null, folder })}
          title={name}
        >
          {icon}
          <span className="name">{name}</span>
          {howMany > 0 && <span className="count">{howMany}</span>}
        </button>
      ))}
      <button className={`nav-item ${calendar ? 'active' : ''}`} onClick={onCalendar} title={tr`Calendario`}>
        <CalendarDays size={16} />
        <span className="name">{tr`Calendario`}</span>
      </button>
      <button
        className="nav-item"
        onClick={onSubscriptions}
        disabled={accounts.length === 0}
        title={tr`Iscrizioni a newsletter e liste`}
      >
        <MailX size={16} />
        <span className="name">{tr`Iscrizioni`}</span>
      </button>
      <button
        className="nav-item"
        onClick={onOpenings}
        disabled={accounts.length === 0}
        title={tr`Le mail inviate con il pixel di lettura, e se sono state aperte`}
      >
        <Eye size={16} />
        <span className="name">{tr`Pixel di lettura`}</span>
      </button>
      {waiting.length > 0 && (
        <button
          className={`nav-item ${late ? 'unread alert' : ''}`}
          onClick={onAwaited}
          title={tr`Messaggi che aspettano una risposta`}
        >
          <Hourglass size={16} />
          <span className="name">{tr`Aspetto risposta`}</span>
          <span className="count">{late || waiting.length}</span>
        </button>
      )}
      {away && (
        <button className="nav-item" onClick={onAway} title={tr`Chi ti scrive riceve la risposta automatica`}>
          <TreePalm size={16} />
          <span className="name">{tr`Risposta automatica`}</span>
        </button>
      )}
      {outbox.count > 0 && (
        <button
          className={`nav-item unread ${outbox.failed ? 'alert' : ''}`}
          onClick={onOutbox}
          title={tr`Posta in uscita`}
        >
          <Clock size={16} />
          <span className="name">{tr`In uscita§posta`}</span>
          <span className="count">{outbox.count}</span>
        </button>
      )}
    </div>
  );

  const themes = visible(topics);
  const categoriesClosed = collapsed[CATEGORIES] ?? false;
  // Still being sorted, with nothing to show yet: the box says so, instead of appearing later by itself.
  const prepare = themes.length === 0 && !!topics?.on && !!topics.preparing;
  const categories = (themes.length > 0 || prepare) && (!rail || narrow) && (
    <div className="nav-gruppo generali categorie">
      <div className="nav-heading">
        <button
          className="nav-account"
          onClick={() => setCollapsed((c) => ({ ...c, [CATEGORIES]: !categoriesClosed }))}
          aria-expanded={!categoriesClosed}
          title={tr`Categorie`}
        >
          <Shapes size={16} />
          <span className="name">{tr`Categorie`}</span>
        </button>
        <button
          className="nav-apri name"
          title={tr`Aggiungi o cambia le categorie`}
          aria-label={tr`Aggiungi o cambia le categorie`}
          onClick={onTopics}
        >
          <Plus size={16} />
        </button>
      </div>
      {!categoriesClosed && prepare && (
        <div className="hint name" role="status" style={{ padding: '0 18px 10px' }}>{tr`Le sto preparando…`}</div>
      )}
      {!categoriesClosed &&
        themes.map((t) => {
          const folder = categoryFolder(t.id);
          return (
            <button
              key={t.id}
              className={`nav-item ${!calendar && sel.accountId === null && sel.folder === folder ? 'active' : ''} ${t.unread ? 'unread' : ''}`}
              onClick={() => onSelect({ accountId: null, folder })}
              onContextMenu={(e) => openMenu(e, { accountId: null, folder })}
              title={t.name}
            >
              <CategoryIcon id={t.id} />
              <span className="name">{t.name}</span>
              {t.unread > 0 && <span className="count">{t.unread}</span>}
            </button>
          );
        })}
    </div>
  );

  return (
    <aside className={`pane sidebar ${rail ? 'rail' : ''}`} onContextMenu={(e) => e.preventDefault()}>
      <div className="brand">
        <Marker />
        <span className="name" style={{ flex: 1 }}>
          Posta
        </span>
        <button
          className={`icon-btn name ${tints ? 'active' : ''}`}
          onClick={() => setTints(!tints)}
          aria-expanded={tints}
          title={tr`Cambia colore`}
          aria-label={tr`Cambia colore`}
        >
          <Palette size={17} />
        </button>
      </div>
      {tints && <ColorChoice value={accent} onChange={onAccent} />}
      <button
        className="btn primary compose-btn"
        onClick={onCompose}
        disabled={accounts.length === 0}
        title={tr`Scrivi`}
      >
        <PenSquare size={16} /> <span className="name">{tr`Scrivi`}</span>
      </button>
      <nav className="nav">
        {place === 'sopra' && general}
        {place === 'sopra' && categories}
        {accounts.map((acc) => {
          const af = folders?.find((f) => f.accountId === acc.id);
          // On a phone, with several mailboxes, all accounts come first: folders only of the open one.
          const closed = collapsed[acc.id] ?? (narrow && accounts.length > 1 && sel.accountId !== acc.id);
          // The narrow bar shows only the mailboxes; widened again, each goes back to how it was left.
          const isCollapsed = closed || (rail && !narrow);
          const here = isCollapsed && !calendar && sel.accountId === acc.id;
          const unread = af?.folders.find((f) => f.specialUse === 'inbox')?.unread ?? 0;
          return (
            <div className="nav-section" key={acc.id} style={{ '--casella': acc.color } as CSSProperties}>
              <div className="nav-heading" onContextMenu={(e) => openMenu(e, { accountId: acc.id, folder: 'INBOX' })}>
                <button
                  className={`nav-account ${here ? 'active' : ''} ${isCollapsed && unread > 0 ? 'unread' : ''}`}
                  title={acc.email}
                  onClick={() => onSelect({ accountId: acc.id, folder: 'INBOX' })}
                >
                  <LogoMono account={acc} />
                  <span className="name">{acc.name}</span>
                  {isCollapsed && unread > 0 && <span className="count">{unread}</span>}
                </button>
                <button
                  className="nav-apri name"
                  aria-expanded={!isCollapsed}
                  title={isCollapsed ? tr`Mostra le cartelle` : tr`Nascondi le cartelle`}
                  aria-label={isCollapsed ? tr`Mostra le cartelle` : tr`Nascondi le cartelle`}
                  onClick={() => setCollapsed((c) => ({ ...c, [acc.id]: !closed }))}
                >
                  {isCollapsed ? <ChevronRight size={16} /> : <ChevronDown size={16} />}
                </button>
              </div>
              {!isCollapsed && (
                <div className="nav-gruppo">
                  {!af && (
                    <div
                      className="nav-loading"
                      role="status"
                      aria-label={tr`Carico le cartelle`}
                      title={tr`Carico le cartelle`}
                    >
                      <div className="spinner" />
                    </div>
                  )}
                  {af?.error && <div className="nav-error">{af.error}</div>}
                  {af &&
                    sortFolders(af.folders).map((f) => {
                      const active = !calendar && sel.accountId === acc.id && sel.folder === f.path;
                      const showCount =
                        f.unread &&
                        f.specialUse !== 'sent' &&
                        f.specialUse !== 'drafts' &&
                        f.specialUse !== 'trash' &&
                        f.specialUse !== 'snoozed';
                      return (
                        <button
                          key={f.path}
                          className={`nav-item ${active ? 'active' : ''} ${showCount ? 'unread' : ''}`}
                          disabled={!f.selectable}
                          style={{
                            paddingLeft: rail || !depth(f) ? undefined : 14 + depth(f) * 16,
                            opacity: f.selectable ? 1 : 0.6,
                          }}
                          onClick={() => onSelect({ accountId: acc.id, folder: f.path })}
                          onContextMenu={(e) => openMenu(e, { accountId: acc.id, folder: f.path })}
                          title={f.path}
                        >
                          {f.specialUse ? SPECIAL_ICON[f.specialUse] : <Folder size={16} />}
                          <span className="name">{folderName(f, af.folders)}</span>
                          {showCount ? <span className="count">{f.unread}</span> : null}
                        </button>
                      );
                    })}
                </div>
              )}
            </div>
          );
        })}
        {place === 'sotto' && categories}
        {place === 'sotto' && general}
      </nav>
      <div className="sidebar-footer">
        <span className="who name" title={userLabel}>
          {userLabel}
        </span>
        <button className="icon-btn" title={tr`Caselle`} onClick={onAccounts}>
          <UserCog size={17} />
        </button>
        <button className="icon-btn" title={tr`Impostazioni`} onClick={onSettings}>
          <Settings size={17} />
        </button>
        <button className="icon-btn" title={tr`Esci`} onClick={onLogout}>
          <LogOut size={17} />
        </button>
        <button
          className="icon-btn rail-toggle desktop-only"
          title={rail ? tr`Allarga la barra` : tr`Stringi la barra`}
          onClick={() => setRail((r) => !r)}
        >
          {rail ? <ChevronRight size={17} /> : <ChevronLeft size={17} />}
        </button>
      </div>
      {menu && (
        <div className="menu folder-menu" style={{ left: menu.x, top: menu.y }}>
          <button
            autoFocus
            onClick={() => {
              setMenu(null);
              onReadAll(menu.sel);
            }}
          >
            <CheckCheck size={16} /> {tr`Segna tutto come letto`}
          </button>
        </div>
      )}
    </aside>
  );
}
