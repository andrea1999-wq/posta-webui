import {
  AlignLeft,
  Archive,
  ArrowLeft,
  ChevronRight,
  AlarmClock,
  CalendarPlus,
  FileDown,
  FolderInput,
  Forward,
  Mail,
  MailOpen,
  PanelsTopLeft,
  MoreVertical,
  Printer,
  ShieldAlert,
  ShieldCheck,
  Star,
  Shapes,
  Tags,
  Trash2,
  type LucideIcon,
} from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { AccountFolders, Address, Category, MessageAction, Topic } from '../../../../shared/types';
import { tr } from '../../core/language';
import type { spamAction } from '../../sorting/spam';
import { CategoryChoices } from '../../list/components/CategoryMenu';
import { MoveChoices } from '../../list/components/MoveMenu';
import { SnoozeChoices } from '../../list/components/SnoozeMenu';
import { TopicChoices } from '../../sorting/components/Topics';

/** What can be done with the open conversation. */
export interface Commands {
  seen: boolean;
  flagged: boolean;
  /** Acts on the whole conversation. */
  perform: (a: MessageAction) => void;
  /** Absent for drafts. */
  onForward?: () => void;
  /** Makes an event out of the message; absent without a calendar to write in. */
  onEvent?: () => void;
  account: AccountFolders | undefined;
  folder: string;
  spam: ReturnType<typeof spamAction>;
  /** Whose group to correct, if there is one. */
  sender?: Address;
  category?: Category;
  onCategory?: (c: Category | null) => void;
  /** The categories, the message's own and how to correct it; absent when they are off. */
  topics?: Topic[];
  topic?: string;
  onTopic?: (id: string | null, sender: boolean) => void;
}
type Panel = 'posticipa' | 'sposta' | 'gruppo' | 'categoria';

/**
 * "More", next to the message: on top the version to show, then all the commands with their icons and printing.
 * Snooze, move and group open in place of the list, with an arrow to go back.
 */
export function MessageMenu({
  commands: c,
  snooze,
  text,
  onText,
  onPrint,
  onPdf,
  isOpen = false,
}: {
  commands?: Commands;
  /** Opens on the snooze choices whenever this number changes (keyboard shortcut). */
  snooze?: number;
  text?: boolean;
  /** Absent if there is only one version. */
  onText?: (yes: boolean) => void;
  onPrint?: () => void;
  onPdf?: () => void;
  isOpen?: boolean;
}) {
  const [open, setOpen] = useState(isOpen);
  const [panel, setPanel] = useState<Panel | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const first = useRef(snooze);
  const openPanel = (p: Panel | null) => {
    setPanel(p);
    setOpen(true);
  };
  useEffect(() => {
    if (snooze !== undefined && first.current !== undefined && snooze !== first.current) openPanel('posticipa');
    first.current = snooze;
  }, [snooze]);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      setOpen(false);
    };
    document.addEventListener('mousedown', close);
    document.addEventListener('keydown', esc, true);
    return () => {
      document.removeEventListener('mousedown', close);
      document.removeEventListener('keydown', esc, true);
    };
  }, [open]);
  const afterwards = (f: () => void) => () => {
    setOpen(false);
    f();
  };
  const item = (
    name: string,
    Icon: LucideIcon,
    f: () => void,
    extra: { filled?: boolean; opens?: boolean; red?: boolean } = {},
  ) => (
    <button
      key={name}
      role="menuitem"
      className={extra.red ? 'rosso' : undefined}
      onClick={extra.opens ? f : afterwards(f)}
    >
      <Icon size={17} fill={extra.filled ? 'currentColor' : 'none'} />
      <span className="grow">{name}</span>
      {extra.opens && <ChevronRight size={15} className="muted" />}
    </button>
  );
  const choices: Record<Panel, () => ReactNode> = {
    posticipa: () => (
      <SnoozeChoices
        heading={tr`Posticipa a`}
        confirmLabel={tr`Posticipa`}
        onPick={(d) => afterwards(() => c!.perform({ type: 'snooze', until: d.toISOString() }))()}
      />
    ),
    sposta: () => (
      <MoveChoices
        account={c!.account}
        exclude={c!.folder}
        onPick={(destination) => afterwards(() => c!.perform({ type: 'move', destination }))()}
      />
    ),
    gruppo: () => (
      <CategoryChoices
        sender={c!.sender!}
        current={c!.category}
        onPick={(g) => afterwards(() => c!.onCategory!(g))()}
      />
    ),
    categoria: () => (
      <TopicChoices topics={c!.topics!} current={c!.topic} onPick={(t, m) => afterwards(() => c!.onTopic!(t, m))()} />
    ),
  };
  return (
    <div className="menu-wrap" ref={ref} onClick={(e) => e.stopPropagation()}>
      <button
        className="icon-btn check-btn"
        title={tr`Altro`}
        aria-label={tr`Altro`}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => (open ? setOpen(false) : openPanel(null))}
      >
        <MoreVertical size={17} />
      </button>
      {open && (
        <div className={`menu message-menu ${panel === 'posticipa' ? 'snooze-menu' : ''}`} role="menu">
          {panel && c ? (
            <>
              <button onClick={() => setPanel(null)}>
                <ArrowLeft size={17} />
                <span className="grow">{tr`Indietro`}</span>
              </button>
              {choices[panel]()}
            </>
          ) : (
            <>
              {onText && (
                <>
                  <div className="segmented wide versioni" role="group" aria-label={tr`Versione del messaggio`}>
                    {(
                      [
                        [false, 'HTML', tr`Versione HTML`, PanelsTopLeft],
                        [true, tr`Testo`, tr`Solo testo`, AlignLeft],
                      ] as const
                    ).map(([v, name, entire, Icon]) => (
                      <button
                        key={name}
                        role="menuitemradio"
                        aria-checked={text === v}
                        aria-label={entire}
                        title={entire}
                        className={text === v ? 'on' : undefined}
                        onClick={afterwards(() => onText(v))}
                      >
                        <Icon size={16} />
                        <span>{name}</span>
                      </button>
                    ))}
                  </div>
                  {(c || onPrint || onPdf) && <hr />}
                </>
              )}
              {c && (
                <>
                  {c.onForward && item(tr`Inoltra`, Forward, c.onForward)}
                  {item(c.seen ? tr`Segna da leggere` : tr`Segna letto`, c.seen ? Mail : MailOpen, () =>
                    c.perform({ type: 'seen', value: !c.seen }),
                  )}
                  {item(
                    c.flagged ? tr`Togli il contrassegno` : tr`Contrassegna`,
                    Star,
                    () => c.perform({ type: 'flagged', value: !c.flagged }),
                    { filled: c.flagged },
                  )}
                  {item(tr`Archivia`, Archive, () => c.perform({ type: 'archive' }))}
                  {item(tr`Posticipa`, AlarmClock, () => setPanel('posticipa'), { opens: true })}
                  {c.onEvent && item(tr`Crea un evento`, CalendarPlus, c.onEvent)}
                  {item(tr`Sposta in…`, FolderInput, () => setPanel('sposta'), { opens: true })}
                  {!!c.topics?.length &&
                    c.onTopic &&
                    item(tr`Categoria`, Shapes, () => setPanel('categoria'), { opens: true })}
                  {c.sender &&
                    c.onCategory &&
                    item(tr`Gruppo del mittente`, Tags, () => setPanel('gruppo'), { opens: true })}
                  {c.spam &&
                    item(c.spam.spam ? tr`È spam` : tr`Non è spam`, c.spam.spam ? ShieldAlert : ShieldCheck, () =>
                      c.perform(c.spam!.action),
                    )}
                  {item(tr`Elimina`, Trash2, () => c.perform({ type: 'delete' }), { red: true })}
                </>
              )}
              {c && onPrint && <hr />}
              {onPrint && item(tr`Stampa`, Printer, onPrint)}
              {onPdf && item(tr`Esporta in PDF`, FileDown, onPdf)}
            </>
          )}
        </div>
      )}
    </div>
  );
}
