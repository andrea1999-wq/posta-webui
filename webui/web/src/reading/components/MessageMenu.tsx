import { AlignLeft, Archive, ArrowLeft, ChevronRight, AlarmClock, CalendarPlus, FileDown, FolderInput, Forward, Mail, MailOpen, PanelsTopLeft, MoreVertical, Printer, ShieldAlert, ShieldCheck, Star, Shapes, Tags, Trash2, type LucideIcon } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { AccountFolders, Address, Category, MessageAction, Topic } from '../../../../shared/types';
import { tr } from '../../core/language';
import type { azioneSpam } from '../../sorting/spam';
import { CategoryChoices } from '../../list/components/CategoryMenu';
import { MoveChoices } from '../../list/components/MoveMenu';
import { SnoozeChoices } from '../../list/components/SnoozeMenu';
import { ScelteCategoria } from '../../sorting/components/Topics';

/** What can be done with the open conversation. */
export interface Comandi {
  seen: boolean;
  flagged: boolean;
  /** Acts on the whole conversation. */
  fai: (a: MessageAction) => void;
  /** Absent for drafts. */
  onInoltra?: () => void;
  /** Makes an event out of the message; absent without a calendar to write in. */
  onEvento?: () => void;
  account: AccountFolders | undefined;
  cartella: string;
  spam: ReturnType<typeof azioneSpam>;
  /** Whose group to correct, if there is one. */
  sender?: Address;
  category?: Category;
  onCategory?: (c: Category | null) => void;
  /** The categories, the message's own and how to correct it; absent when they are off. */
  topics?: Topic[];
  topic?: string;
  onTopic?: (id: string | null, mittente: boolean) => void;
}
type Pannello = 'posticipa' | 'sposta' | 'gruppo' | 'categoria';

/**
 * "More", next to the message: on top the version to show, then all the commands with their icons and printing.
 * Snooze, move and group open in place of the list, with an arrow to go back.
 */
export function MessageMenu({
  comandi: c,
  posticipa,
  testo,
  onTesto,
  onStampa,
  onPdf,
  aperto = false,
}: {
  comandi?: Comandi;
  /** Opens on the snooze choices whenever this number changes (keyboard shortcut). */
  posticipa?: number;
  testo?: boolean;
  /** Absent if there is only one version. */
  onTesto?: (si: boolean) => void;
  onStampa?: () => void;
  onPdf?: () => void;
  aperto?: boolean;
}) {
  const [open, setOpen] = useState(aperto);
  const [pannello, setPannello] = useState<Pannello | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const primo = useRef(posticipa);
  const apri = (p: Pannello | null) => {
    setPannello(p);
    setOpen(true);
  };
  useEffect(() => {
    if (posticipa !== undefined && primo.current !== undefined && posticipa !== primo.current) apri('posticipa');
    primo.current = posticipa;
  }, [posticipa]);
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
  const poi = (f: () => void) => () => {
    setOpen(false);
    f();
  };
  const voce = (nome: string, Icona: LucideIcon, f: () => void, extra: { pieno?: boolean; apre?: boolean; rosso?: boolean } = {}) => (
    <button key={nome} role="menuitem" className={extra.rosso ? 'rosso' : undefined} onClick={extra.apre ? f : poi(f)}>
      <Icona size={17} fill={extra.pieno ? 'currentColor' : 'none'} />
      <span className="grow">{nome}</span>
      {extra.apre && <ChevronRight size={15} className="muted" />}
    </button>
  );
  const scelte: Record<Pannello, () => ReactNode> = {
    posticipa: () => <SnoozeChoices heading={tr`Posticipa a`} confirmLabel={tr`Posticipa`} onPick={(d) => poi(() => c!.fai({ type: 'snooze', until: d.toISOString() }))()} />,
    sposta: () => <MoveChoices account={c!.account} exclude={c!.cartella} onPick={(destination) => poi(() => c!.fai({ type: 'move', destination }))()} />,
    gruppo: () => <CategoryChoices sender={c!.sender!} current={c!.category} onPick={(g) => poi(() => c!.onCategory!(g))()} />,
    categoria: () => <ScelteCategoria topics={c!.topics!} attuale={c!.topic} onPick={(t, m) => poi(() => c!.onTopic!(t, m))()} />,
  };
  return (
    <div className="menu-wrap" ref={ref} onClick={(e) => e.stopPropagation()}>
      <button className="icon-btn check-btn" title={tr`Altro`} aria-label={tr`Altro`} aria-haspopup="menu" aria-expanded={open} onClick={() => (open ? setOpen(false) : apri(null))}>
        <MoreVertical size={17} />
      </button>
      {open && (
        <div className={`menu message-menu ${pannello === 'posticipa' ? 'snooze-menu' : ''}`} role="menu">
          {pannello && c ? (
            <>
              <button onClick={() => setPannello(null)}>
                <ArrowLeft size={17} />
                <span className="grow">{tr`Indietro`}</span>
              </button>
              {scelte[pannello]()}
            </>
          ) : (
            <>
              {onTesto && (
                <>
                  <div className="segmented wide versioni" role="group" aria-label={tr`Versione del messaggio`}>
                    {([[false, 'HTML', tr`Versione HTML`, PanelsTopLeft], [true, tr`Testo`, tr`Solo testo`, AlignLeft]] as const).map(([v, nome, intero, Icona]) => (
                      <button key={nome} role="menuitemradio" aria-checked={testo === v} aria-label={intero} title={intero} className={testo === v ? 'on' : undefined} onClick={poi(() => onTesto(v))}>
                        <Icona size={16} />
                        <span>{nome}</span>
                      </button>
                    ))}
                  </div>
                  {(c || onStampa || onPdf) && <hr />}
                </>
              )}
              {c && (
                <>
                  {c.onInoltra && voce(tr`Inoltra`, Forward, c.onInoltra)}
                  {voce(c.seen ? tr`Segna da leggere` : tr`Segna letto`, c.seen ? Mail : MailOpen, () => c.fai({ type: 'seen', value: !c.seen }))}
                  {voce(c.flagged ? tr`Togli il contrassegno` : tr`Contrassegna`, Star, () => c.fai({ type: 'flagged', value: !c.flagged }), { pieno: c.flagged })}
                  {voce(tr`Archivia`, Archive, () => c.fai({ type: 'archive' }))}
                  {voce(tr`Posticipa`, AlarmClock, () => setPannello('posticipa'), { apre: true })}
                  {c.onEvento && voce(tr`Crea un evento`, CalendarPlus, c.onEvento)}
                  {voce(tr`Sposta in…`, FolderInput, () => setPannello('sposta'), { apre: true })}
                  {!!c.topics?.length && c.onTopic && voce(tr`Categoria`, Shapes, () => setPannello('categoria'), { apre: true })}
                  {c.sender && c.onCategory && voce(tr`Gruppo del mittente`, Tags, () => setPannello('gruppo'), { apre: true })}
                  {c.spam && voce(c.spam.spam ? tr`È spam` : tr`Non è spam`, c.spam.spam ? ShieldAlert : ShieldCheck, () => c.fai(c.spam!.action))}
                  {voce(tr`Elimina`, Trash2, () => c.fai({ type: 'delete' }), { rosso: true })}
                </>
              )}
              {c && onStampa && <hr />}
              {onStampa && voce(tr`Stampa`, Printer, onStampa)}
              {onPdf && voce(tr`Esporta in PDF`, FileDown, onPdf)}
            </>
          )}
        </div>
      )}
    </div>
  );
}
