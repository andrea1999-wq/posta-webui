import { CircleAlert, CircleCheck, Info, LoaderCircle, ShieldAlert, ShieldCheck, ShieldX, X } from 'lucide-react';
import type { MessageCheck } from '../../../shared/types';
import { tr } from '../lingua';

const TITOLO = { ok: tr`Non ho trovato niente di sospetto`, warning: tr`Fai attenzione`, danger: tr`Questo messaggio è pericoloso` };
const SCUDO = { ok: ShieldCheck, warning: ShieldAlert, danger: ShieldX };
const SEGNO = { ok: CircleCheck, info: Info, warning: CircleAlert, danger: CircleAlert };

/** L'esito del controllo di un messaggio: virus e segni di truffa. */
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
