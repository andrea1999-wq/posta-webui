import {
  CircleAlert,
  CircleCheck,
  Info,
  LoaderCircle,
  Shield,
  ShieldAlert,
  ShieldCheck,
  ShieldX,
  X,
} from 'lucide-react';
import { useState, type MouseEvent } from 'react';
import type { MessageCheck } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';

const TITLE = {
  ok: tr`Non ho trovato niente di sospetto`,
  warning: tr`Fai attenzione`,
  danger: tr`Questo messaggio è pericoloso`,
};
const SHIELD = { ok: ShieldCheck, warning: ShieldAlert, danger: ShieldX };
const MARKER = { ok: CircleCheck, info: Info, warning: CircleAlert, danger: CircleAlert };

/** Opened by itself whenever the shield is orange or red; a good outcome stays behind the button. */
export const toShow = (asked: boolean, closed: boolean, check?: Pick<MessageCheck, 'verdict'>): boolean =>
  asked || (!closed && !!check && check.verdict !== 'ok');

/** True if these attachments can be opened: no virus, or the user wants them all the same. */
export async function askIfBlocked(
  check: Pick<MessageCheck, 'blocked'> | undefined,
  names: string[],
): Promise<boolean> {
  const blockedNames = names.filter((n) => check?.blocked?.includes(n));
  return (
    !blockedNames.length ||
    confirm(tr`Allegato pericoloso`, tr`Scarica lo stesso`, {
      text: tr`L'antivirus ha bloccato ${blockedNames.join(', ')}. Aprilo solo se sai per certo cos'è.`,
      danger: true,
    })
  );
}

/** The shield in the message header: once checked it takes the colour and shape of the outcome, and says it in words too. */
export function CheckButton({
  check,
  open,
  onClick,
}: {
  check?: Pick<MessageCheck, 'verdict'>;
  open: boolean;
  onClick: (e: MouseEvent) => void;
}) {
  const ShieldIcon = check ? SHIELD[check.verdict] : Shield;
  return (
    <button
      className={`icon-btn check-btn ${check?.verdict ?? ''} ${open ? 'active' : ''}`}
      title={check ? TITLE[check.verdict] : tr`Controlla se ci sono virus o truffe`}
      aria-expanded={open}
      onClick={onClick}
    >
      <ShieldIcon size={17} />
    </button>
  );
}

/** The outcome of a message check: viruses and signs of fraud. */
export function CheckResult({
  check,
  loading,
  error,
  onClose,
  onRetry,
  onWrong,
}: {
  check?: MessageCheck;
  loading: boolean;
  error: Error | null;
  onClose: () => void;
  onRetry: () => void;
  onWrong: (wrong: boolean) => Promise<void>;
}) {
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
  const ShieldIcon = SHIELD[check.verdict];
  return (
    <div className={`verdict ${check.verdict}`} role="status">
      <div className="verdict-head">
        <ShieldIcon size={18} />
        <b className="grow">{TITLE[check.verdict]}</b>
        <button className="icon-btn" title={tr`Chiudi`} onClick={onClose}>
          <X size={16} />
        </button>
      </div>
      <ul>
        {check.notes.map((n) => {
          const Marker = MARKER[n.level];
          return (
            <li key={n.text} className={n.level}>
              <Marker size={15} />
              <span>{n.text}</span>
            </li>
          );
        })}
      </ul>
      <div className="muted">
        {check.verdict === 'ok'
          ? tr`Non è una garanzia: se il messaggio ti chiede soldi, dati o fretta, verifica per un'altra via.`
          : tr`Nel dubbio non aprire allegati e collegamenti e non rispondere: contatta il mittente per un'altra via.`}
      </div>
      {canReport(check) && <WrongWarning check={check} onWrong={onWrong} />}
    </div>
  );
}

/** There is a warning to call wrong, or a report to take back; an older server can't learn it and doesn't say. */
export const canReport = (check: Pick<MessageCheck, 'verdict' | 'reported'>): boolean =>
  check.reported === true || (check.reported === false && check.verdict !== 'ok');

function WrongWarning({
  check,
  onWrong,
}: {
  check: Pick<MessageCheck, 'verdict' | 'reported'>;
  onWrong: (wrong: boolean) => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [done, setDone] = useState('');
  const say = async () => {
    const wrong = !check.reported;
    // It opens again what was blocked: that's worth a question.
    if (
      wrong &&
      check.verdict === 'danger' &&
      !(await confirm(tr`Segnalare l'avviso come sbagliato?`, tr`Avviso sbagliato`, {
        text: tr`Questo messaggio e i suoi allegati non saranno più bloccati. Fallo solo se sai per certo che sono sicuri.`,
        danger: true,
      }))
    )
      return;
    setBusy(true);
    setError('');
    setDone('');
    try {
      await onWrong(wrong);
      setDone(wrong ? tr`Fatto: Posta ne impara e avviserà meno per messaggi simili.` : tr`Segnalazione ritirata.`);
    } catch (err) {
      setError((err as Error).message);
    }
    setBusy(false);
  };
  return (
    <div className="verdict-wrong">
      <button className="btn" disabled={busy} onClick={() => void say()}>
        {check.reported ? tr`Ritira la segnalazione` : tr`Avviso sbagliato`}
      </button>
      <span className="muted" role={error ? 'alert' : 'status'}>
        {error ||
          done ||
          tr`Vale per questo messaggio e i suoi allegati. Posta ne impara e avviserà meno per quelli simili.`}
      </span>
    </div>
  );
}
