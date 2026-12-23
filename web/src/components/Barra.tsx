import { CalendarDays, Folder, Inbox, Settings } from 'lucide-react';

/** Barra in basso, solo sul telefono: le quattro pagine dell'app a portata di pollice. */
export function Barra({ view, unread, onMail, onCalendar, onFolders, onSettings }: { view: 'list' | 'calendar' | 'nav' | 'reader'; unread: number; onMail: () => void; onCalendar: () => void; onFolders: () => void; onSettings: () => void }) {
  return (
    <nav className="barra vetro" aria-label="Pagine" aria-hidden={view === 'reader'}>
      <button className={view === 'list' || view === 'reader' ? 'on' : ''} aria-current={view === 'list' ? 'page' : undefined} onClick={onMail}>
        <Inbox size={22} />
        Posta
        {unread > 0 && <span className="numeretto">{unread > 99 ? '99+' : unread}</span>}
      </button>
      <button className={view === 'calendar' ? 'on' : ''} aria-current={view === 'calendar' ? 'page' : undefined} onClick={onCalendar}>
        <CalendarDays size={22} />
        Calendario
      </button>
      <button className={view === 'nav' ? 'on' : ''} aria-current={view === 'nav' ? 'page' : undefined} onClick={onFolders}>
        <Folder size={22} />
        Cartelle
      </button>
      <button onClick={onSettings}>
        <Settings size={22} />
        Opzioni
      </button>
    </nav>
  );
}
