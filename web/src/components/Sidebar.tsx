import {
  AlarmClock,
  Archive,
  CalendarDays,
  CheckCheck,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Clock,
  File,
  Folder,
  Inbox,
  LogOut,
  MailX,
  Palette,
  PenSquare,
  Send,
  Settings,
  ShieldAlert,
  Star,
  Trash2,
  UserCog,
  Layers,
} from 'lucide-react';
import { useEffect, useState, type MouseEvent as ReactMouse, type ReactNode } from 'react';
import type { AccentColor, AccountFolders, AccountView, FolderView, SpecialUse } from '../../../shared/types';
import type { MailboxSel } from '../api';
import { tr } from '../lingua';
import { ALL_SENT } from '../routing';
import { SceltaColore, Segno } from './Colore';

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
/** Nome italiano delle cartelle speciali, comunque le chiami il server. */
export const FOLDER_LABEL: Partial<Record<SpecialUse, string>> = {
  inbox: tr`Posta in arrivo`,
  sent: tr`Inviati`,
  drafts: tr`Bozze`,
  trash: tr`Cestino`,
  archive: tr`Archivio`,
  junk: tr`Spam`,
  snoozed: tr`Posticipati`,
};
const SPECIAL_ORDER: SpecialUse[] = ['inbox', 'snoozed', 'drafts', 'sent', 'archive', 'junk', 'trash'];

function sortFolders(folders: FolderView[]): FolderView[] {
  const rank = (f: FolderView) => {
    const i = f.specialUse ? SPECIAL_ORDER.indexOf(f.specialUse) : -1;
    return i === -1 ? 100 : i;
  };
  return [...folders].sort((a, b) => rank(a) - rank(b) || a.path.localeCompare(b.path));
}

/** Nome italiano, tranne se un'altra cartella si chiama già così: due uguali non si distinguerebbero. */
export function folderName(f: FolderView, all: FolderView[]): string {
  const label = f.specialUse && FOLDER_LABEL[f.specialUse];
  return label && !all.some((o) => o !== f && !o.specialUse && o.name.toLowerCase() === label.toLowerCase()) ? label : f.name;
}

function depth(f: FolderView): number {
  if (!f.parentPath || !f.delimiter) return 0;
  return f.parentPath.split(f.delimiter).length;
}

interface Props {
  accounts: AccountView[];
  folders: AccountFolders[] | undefined;
  sel: MailboxSel;
  onSelect: (sel: MailboxSel) => void;
  /** Si sta guardando il calendario: nessuna cartella è quella aperta. */
  calendar: boolean;
  onCalendar: () => void;
  onSubscriptions: () => void;
  onReadAll: (sel: MailboxSel) => void;
  onCompose: () => void;
  onAccounts: () => void;
  onSettings: () => void;
  accent: AccentColor;
  onAccent: (c: AccentColor) => void;
  /** Messaggi nella posta in uscita; la voce compare solo se ce ne sono. */
  outbox: { count: number; failed: boolean };
  onOutbox: () => void;
  onLogout: () => void;
  userLabel: string;
}

export function Sidebar({ accounts, folders, sel, onSelect, calendar, onCalendar, onSubscriptions, onReadAll, onCompose, onAccounts, onSettings, accent, onAccent, outbox, onOutbox, onLogout, userLabel }: Props) {
  const [tinte, setTinte] = useState(false);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [rail, setRail] = useState(() => localStorage.getItem('navRail') === '1');
  useEffect(() => localStorage.setItem('navRail', rail ? '1' : '0'), [rail]);
  /** Tasto destro (o tocco lungo) su una cartella. */
  const [menu, setMenu] = useState<{ x: number; y: number; sel: MailboxSel } | null>(null);
  const openMenu = (e: ReactMouse, sel: MailboxSel) => {
    e.preventDefault();
    e.stopPropagation();
    setMenu({ x: Math.min(e.clientX, window.innerWidth - 230), y: Math.min(e.clientY, window.innerHeight - 60), sel });
  };
  useEffect(() => {
    if (!menu) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !(e.target as Element | null)?.closest?.('.folder-menu')) setMenu(null);
    };
    const kinds = ['mousedown', 'touchstart', 'keydown', 'scroll', 'resize', 'blur'];
    for (const k of kinds) window.addEventListener(k, close, true);
    return () => kinds.forEach((k) => window.removeEventListener(k, close, true));
  }, [menu]);
  const totalUnread = (folders ?? []).reduce((sum, a) => sum + (a.folders.find((f) => f.specialUse === 'inbox')?.unread ?? 0), 0);

  return (
    <aside className={`pane sidebar ${rail ? 'rail' : ''}`} onContextMenu={(e) => e.preventDefault()}>
      <div className="brand">
        <Segno />
        <span className="name desktop-only" style={{ flex: 1 }}>Posta</span>
        <span className="mobile-only">{tr`Cartelle`}</span>
        <button className={`icon-btn name ${tinte ? 'active' : ''}`} onClick={() => setTinte(!tinte)} aria-expanded={tinte} title={tr`Cambia colore`} aria-label={tr`Cambia colore`}>
          <Palette size={17} />
        </button>
      </div>
      {tinte && <SceltaColore value={accent} onChange={onAccent} />}
      <button className="btn primary compose-btn" onClick={onCompose} disabled={accounts.length === 0} title={tr`Scrivi`}>
        <PenSquare size={16} /> <span className="name">{tr`Scrivi`}</span>
      </button>
      <nav className="nav">
        {accounts.length > 1 && (
          <div className="nav-section">
            <div className="nav-heading fisso">
              <Layers size={13} />
              <span className="name">{tr`Tutte le caselle`}</span>
            </div>
            <div className="nav-gruppo">
              <button
                className={`nav-item ${!calendar && sel.accountId === null && sel.folder !== ALL_SENT ? 'active' : ''} ${totalUnread ? 'unread' : ''}`}
                onClick={() => onSelect({ accountId: null, folder: 'INBOX' })}
                onContextMenu={(e) => openMenu(e, { accountId: null, folder: 'INBOX' })}
                title={`${tr`Posta in arrivo`} · ${tr`Tutte le caselle`}`}
              >
                <Inbox size={16} />
                <span className="name">{tr`Posta in arrivo`}</span>
                {totalUnread > 0 && <span className="count">{totalUnread}</span>}
              </button>
              <button
                className={`nav-item ${!calendar && sel.accountId === null && sel.folder === ALL_SENT ? 'active' : ''}`}
                onClick={() => onSelect({ accountId: null, folder: ALL_SENT })}
                title={`${tr`Inviati`} · ${tr`Tutte le caselle`}`}
              >
                <Send size={16} />
                <span className="name">{tr`Inviati`}</span>
              </button>
            </div>
          </div>
        )}
        <div className="nav-gruppo">
        <button className={`nav-item ${calendar ? 'active' : ''}`} onClick={onCalendar} title={tr`Calendario`}>
          <CalendarDays size={16} />
          <span className="name">{tr`Calendario`}</span>
        </button>
        <button className="nav-item" onClick={onSubscriptions} disabled={accounts.length === 0} title={tr`Iscrizioni a newsletter e liste`}>
          <MailX size={16} />
          <span className="name">{tr`Iscrizioni`}</span>
        </button>
        {outbox.count > 0 && (
          <button className={`nav-item unread ${outbox.failed ? 'alert' : ''}`} onClick={onOutbox} title={tr`Posta in uscita`}>
            <Clock size={16} />
            <span className="name">{tr`In uscita§posta`}</span>
            <span className="count">{outbox.count}</span>
          </button>
        )}
        </div>
        {accounts.map((acc) => {
          const af = folders?.find((f) => f.accountId === acc.id);
          const isCollapsed = !rail && collapsed[acc.id];
          return (
            <div className="nav-section" key={acc.id}>
              <button
                className="nav-heading"
                onClick={() => setCollapsed((c) => ({ ...c, [acc.id]: !c[acc.id] }))}
                onContextMenu={(e) => openMenu(e, { accountId: acc.id, folder: 'INBOX' })}
                title={acc.name}
              >
                {isCollapsed ? <ChevronRight size={13} /> : <ChevronDown size={13} />}
                <span className="dot" style={{ background: acc.color }} />
                <span className="name" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{acc.name}</span>
              </button>
              {!isCollapsed && (
                <div className="nav-gruppo">
                  {!af && (
                    <div className="nav-loading" role="status" aria-label={tr`Carico le cartelle`} title={tr`Carico le cartelle`}>
                      <div className="spinner" />
                    </div>
                  )}
                  {af?.error && <div className="nav-error">{af.error}</div>}
                  {af &&
                    sortFolders(af.folders).map((f) => {
                      const active = !calendar && sel.accountId === acc.id && sel.folder === f.path;
                      const showCount = f.unread && f.specialUse !== 'sent' && f.specialUse !== 'drafts' && f.specialUse !== 'trash' && f.specialUse !== 'snoozed';
                      return (
                        <button
                          key={f.path}
                          className={`nav-item ${active ? 'active' : ''} ${showCount ? 'unread' : ''}`}
                          disabled={!f.selectable}
                          style={{ paddingLeft: rail || !depth(f) ? undefined : 14 + depth(f) * 16, opacity: f.selectable ? 1 : 0.6 }}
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
