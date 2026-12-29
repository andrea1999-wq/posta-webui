import { CircleAlert, CircleCheck, Info, LoaderCircle, Shield, ShieldAlert, ShieldCheck, ShieldX, X } from 'lucide-react';
import type { MouseEvent } from 'react';
import type { MessageCheck } from '../../../../shared/types';
import { conferma } from '../../core/dialogs';
import { tr } from '../../core/language';

const TITOLO = { ok: tr`Non ho trovato niente di sospetto`, warning: tr`Fai attenzione`, danger: tr`Questo messaggio è pericoloso` };
const SCUDO = { ok: ShieldCheck, warning: ShieldAlert, danger: ShieldX };
const SEGNO = { ok: CircleCheck, info: Info, warning: CircleAlert, danger: CircleAlert };

/** Opened by itself whenever the shield is orange or red; a good outcome stays behind the button. */
export const daMostrare = (chiesto: boolean, chiuso: boolean, check?: Pick<MessageCheck, 'verdict'>): boolean => chiesto || (!chiuso && !!check && check.verdict !== 'ok');

/** True if these attachments can be opened: no virus, or the user wants them all the same. */
export async function chiediSeBloccato(check: Pick<MessageCheck, 'blocked'> | undefined, nomi: string[]): Promise<boolean> {
  const presi = nomi.filter((n) => check?.blocked?.includes(n));
  return !presi.length || conferma(tr`Allegato pericoloso`, tr`Scarica lo stesso`, { testo: tr`L'antivirus ha bloccato ${presi.join(', ')}. Aprilo solo se sai per certo cos'è.`, pericolo: true });
}

/** The shield in the message header: once checked it takes the colour and shape of the outcome, and says it in words too. */
export function CheckButton({ check, open, onClick }: { check?: Pick<MessageCheck, 'verdict'>; open: boolean; onClick: (e: MouseEvent) => void }) {
  const Scudo = check ? SCUDO[check.verdict] : Shield;
  return (
    <button className={`icon-btn check-btn ${check?.verdict ?? ''} ${open ? 'active' : ''}`} title={check ? TITOLO[check.verdict] : tr`Controlla se ci sono virus o truffe`} aria-expanded={open} onClick={onClick}>
      <Scudo size={17} />
    </button>
  );
}

/** The outcome of a message check: viruses and signs of fraud. */
export function CheckResult({ check, loading, error, onClose, onRetry }: { check?: MessageCheck; loading: boolean; error: Error | null; onClose: () => void; onRetry: () => void }) {
  if (loading)
    return (
      <div className="notice">
        <LoaderCircle size={16} className="spin" />
        <span className="grow">{tr`Controllo allegati, mittente e collegamenti…`}</span>
      </div>
    );
  if (error || !check)
    return (
      <div className="notice">
        <CircleAlert size={16} />
        <span className="grow">{tr`Controllo non riuscito: ${error?.message}`}</span>
        <button className="btn" onClick={onRetry}>
          {tr`Riprova`}
        </button>
      </div>
    );
  const Scudo = SCUDO[check.verdict];
  return (
    <div className={`verdict ${check.verdict}`} role="status">
      <div className="verdict-head">
        <Scudo size={18} />
        <b className="grow">{TITOLO[check.verdict]}</b>
        <button className="icon-btn" title={tr`Chiudi`} onClick={onClose}>
          <X size={16} />
        </button>
      </div>
      <ul>
        {check.notes.map((n) => {
          const Segno = SEGNO[n.level];
          return (
            <li key={n.text} className={n.level}>
              <Segno size={15} />
              <span>{n.text}</span>
            </li>
          );
        })}
      </ul>
      <div className="muted">{check.verdict === 'ok' ? tr`Non è una garanzia: se il messaggio ti chiede soldi, dati o fretta, verifica per un'altra via.` : tr`Nel dubbio non aprire allegati e collegamenti e non rispondere: contatta il mittente per un'altra via.`}</div>
    </div>
  );
}
