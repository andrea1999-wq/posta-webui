import { Plus, TreePalm } from 'lucide-react';
import { useState } from 'react';
import type { Away, OfficeAway } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { useAccounts } from '../../core/hooks';
import { tr } from '../../core/language';
import { HOME_AGAIN, period, useAway, useAwayChanges, useOfficeAway } from '../away';
import { AwayForm } from './AwayForm';

/** The automatic answer: one's own, and for whoever manages the server also other people's. */
export function AwaySettings({ manager }: { manager: boolean }) {
  const { data, error } = useAway();
  const accounts = useAccounts(true).data ?? [];
  const changes = useAwayChanges();
  if (error) return <div className="error-text">{error.message}</div>;
  if (!data) return <div className="hint">{tr`Carico…`}</div>;
  const name = (id: string) => accounts.find((a) => a.id === id)?.name ?? '';
  const answering = data.active
    .map((x) => name(x.accountId))
    .filter(Boolean)
    .join(', ');
  const decided = data.office.filter((x) => data.active.some((y) => y.office && y.accountId === x.accountId));
  return (
    <>
      {answering && (
        <div className="notice">
          <TreePalm size={17} />
          <span className="grow">{tr`Oggi rispondono da sole: ${answering}`}</span>
        </div>
      )}
      {decided.map((x) => (
        <div
          key={x.accountId}
          className="hint"
        >{tr`Per ${name(x.accountId)} l’ha accesa chi gestisce il server (${period(x.away)}). Se accendi la tua, vale la tua.`}</div>
      ))}
      <AwayForm key={JSON.stringify(data.own)} away={data.own} accounts={accounts} onSave={changes.mine} />
      <div className="hint">{tr`Risponde una volta sola a ogni persona, anche con Posta chiusa. Mai a newsletter, liste, programmi e a chi ti scrive in copia nascosta.`}</div>
      {manager && <ForOthers />}
    </>
  );
}
function ForOthers() {
  const { data: list, error } = useOfficeAway();
  const changes = useAwayChanges();
  const [open, setOpen] = useState<string | null>(null);
  const [failed, setFailed] = useState('');
  if (error) return <div className="error-text">{error.message}</div>;
  if (!list) return null;
  const others = (email: string) => list.filter((x) => x.email !== email);
  const save = async (x: OfficeAway, old: string) => {
    await changes.office([...others(old).filter((y) => y.email !== x.email.trim().toLowerCase()), x]);
    setOpen(null);
  };
  const removeAway = async (x: OfficeAway) => {
    if (await confirm(tr`Eliminare la risposta automatica di ${x.email}?`, tr`Elimina`, { danger: true }))
      await changes.office(others(x.email)).catch((err: Error) => setFailed(err.message));
  };
  const state = (a: Away) => (a.on ? period(a) : tr`spenta§risposta`);
  return (
    <div>
      <span className="label">{tr`Per gli altri`}</span>
      <div className="hint">{tr`Per chi è via e non l’ha accesa, o non lavora più qui. Vale per le caselle collegate a questo server, finché la persona non accende la sua.`}</div>
      {list.length > 0 && (
        <ul className="signature-list">
          {list.map((x) => (
            <li key={x.email}>
              <div className="signature-head">
                <span className="grow">
                  <b>{x.email}</b>
                  <span className="sub">{state(x.away)}</span>
                </span>
                <button
                  type="button"
                  className="btn"
                  aria-expanded={open === x.email}
                  onClick={() => setOpen(open === x.email ? null : x.email)}
                >{tr`Modifica`}</button>
                <button type="button" className="btn ghost" onClick={() => void removeAway(x)}>{tr`Elimina`}</button>
              </div>
              {open === x.email && (
                <AwayForm
                  away={x.away}
                  email={x.email}
                  onSave={(away, email) => save({ email: email!, away }, x.email)}
                />
              )}
            </li>
          ))}
        </ul>
      )}
      {open === '' ? (
        <div className="signature-panel">
          <AwayForm
            away={{ ...HOME_AGAIN, on: true }}
            email=""
            onSave={(away, email) => save({ email: email!, away }, '')}
          />
        </div>
      ) : (
        <button type="button" className="btn" onClick={() => setOpen('')}>
          <Plus size={16} /> {tr`Per un’altra persona`}
        </button>
      )}
      {failed && (
        <div role="alert" className="error-text">
          {failed}
        </div>
      )}
    </div>
  );
}
