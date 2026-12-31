import { useState } from 'react';
import type { AccountView, Preferences, Signature, SignatureUse } from '../../../../shared/types';
import { tr } from '../../core/language';
import { usable, type Kind } from '../choose';

/** In a `<select>`, the choice of doing as elsewhere. */
const SAME = '*';
const PHOTOS = [400, 800, 1600, 0];

/** Which signature goes by itself under new messages and under replies, mailbox by mailbox. */
export function WhereUsed({
  prefs,
  use,
  all,
  accounts,
  save,
}: {
  prefs: Preferences;
  use: SignatureUse;
  all: Signature[];
  accounts: AccountView[];
  save: (p: Preferences) => Promise<void>;
}) {
  const [box, setBox] = useState('');
  const change = (u: Partial<SignatureUse>) => void save({ ...prefs, signatureUse: { ...use, ...u } });
  const mine = usable(all, box);
  const chosen = use.boxes[box] ?? { fresh: null, reply: null };
  const differs = (id: string) => !!use.boxes[id] && (use.boxes[id].fresh !== null || use.boxes[id].reply !== null);
  const pick = (kind: Kind, label: string, same: string | null) => {
    const id = chosen[kind];
    const known = id === '' || mine.some((s) => s.id === id);
    return (
      <div>
        <label className="label" htmlFor={`signature-${kind}`}>
          {label}
        </label>
        <select
          id={`signature-${kind}`}
          className="select"
          value={known ? id! : same ? SAME : ''}
          onChange={(e) =>
            change({
              boxes: { ...use.boxes, [box]: { ...chosen, [kind]: e.target.value === SAME ? null : e.target.value } },
            })
          }
        >
          {same && <option value={SAME}>{same}</option>}
          <option value="">{tr`Nessuna firma`}</option>
          {mine.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </div>
    );
  };
  return (
    <div className="signature-use">
      <span className="label">{tr`Quale usare`}</span>
      {accounts.length > 1 && (
        <select className="select" aria-label={tr`Casella`} value={box} onChange={(e) => setBox(e.target.value)}>
          <option value="">{tr`Tutte le caselle`}</option>
          {accounts.map((a) => (
            <option key={a.id} value={a.id}>
              {a.name}
              {differs(a.id) && ` ${tr`(diversa)`}`}
            </option>
          ))}
        </select>
      )}
      <div className="grid2">
        {pick('fresh', tr`Messaggi nuovi`, box ? tr`Come per tutte le caselle` : null)}
        {pick('reply', tr`Risposte e inoltri`, box ? tr`Come per tutte le caselle` : tr`Come nei messaggi nuovi`)}
      </div>
      <div className="hint">{tr`Mentre scrivi puoi sempre sceglierne un’altra, con il pulsante della firma in basso.`}</div>
      <label className="check">
        <input type="checkbox" checked={use.line} onChange={(e) => change({ line: e.target.checked })} />
        {tr`Riga “--” sopra la firma`}
      </label>
      <div>
        <label className="label" htmlFor="signature-photo">{tr`Foto nelle firme`}</label>
        <select
          id="signature-photo"
          className="select"
          value={use.photo}
          onChange={(e) => change({ photo: Number(e.target.value) })}
        >
          {[...new Set([...PHOTOS, use.photo])].map((n) => (
            <option key={n} value={n}>
              {n ? tr`Larghe al massimo ${n} pixel` : tr`Come sono`}
            </option>
          ))}
        </select>
        <div className="hint">{tr`Una firma parte con ogni messaggio: foto più piccole, messaggi più leggeri. Vale per quelle che aggiungi da ora.`}</div>
      </div>
    </div>
  );
}
