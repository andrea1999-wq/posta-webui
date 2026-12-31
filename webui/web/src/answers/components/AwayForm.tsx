import { Save } from 'lucide-react';
import { useId, useState } from 'react';
import type { AccountView, Away } from '../../../../shared/types';
import { tr } from '../../core/language';

/** Saved with the button: half a text must not go to anybody. `email`: whose it is, when it isn't one's own. */
export function AwayForm({
  away,
  accounts = [],
  email,
  onSave,
}: {
  away: Away;
  accounts?: AccountView[];
  email?: string;
  onSave: (a: Away, email?: string) => Promise<unknown>;
}) {
  const id = useId();
  const [a, setA] = useState(away);
  const [who, setWho] = useState(email ?? '');
  const [state, setState] = useState<'' | 'busy' | 'saved'>('');
  const [error, setError] = useState('');
  const set = (x: Partial<Away>) => {
    setA({ ...a, ...x });
    setState('');
  };
  const save = async () => {
    setState('busy');
    setError('');
    try {
      await onSave(a, who);
      setState('saved');
    } catch (err) {
      setError((err as Error).message);
      setState('');
    }
  };
  const all = !a.accounts.length;
  return (
    <form
      className="away-form"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      {email !== undefined && (
        <div>
          <label className="label" htmlFor={`${id}who`}>{tr`Indirizzo email`}</label>
          <input
            id={`${id}who`}
            className="input"
            type="email"
            required
            placeholder="anna@example.com"
            value={who}
            onChange={(e) => {
              setWho(e.target.value);
              setState('');
            }}
          />
        </div>
      )}
      <label className="check">
        <input type="checkbox" checked={a.on} onChange={(e) => set({ on: e.target.checked })} />{' '}
        {tr`Rispondi in automatico`}
      </label>
      <div className="grid2">
        <div>
          <label className="label" htmlFor={`${id}from`}>{tr`Primo giorno`}</label>
          <input
            id={`${id}from`}
            type="date"
            className="input"
            value={a.from ?? ''}
            onChange={(e) => set({ from: e.target.value || null })}
          />
        </div>
        <div>
          <label className="label" htmlFor={`${id}until`}>{tr`Ultimo giorno`}</label>
          <input
            id={`${id}until`}
            type="date"
            className="input"
            min={a.from ?? undefined}
            value={a.until ?? ''}
            onChange={(e) => set({ until: e.target.value || null })}
          />
        </div>
      </div>
      <div>
        <label className="label" htmlFor={`${id}subject`}>{tr`Oggetto`}</label>
        <input
          id={`${id}subject`}
          className="input"
          maxLength={200}
          placeholder={tr`Vuoto: “Risposta automatica” e l’oggetto del messaggio`}
          value={a.subject}
          onChange={(e) => set({ subject: e.target.value })}
        />
      </div>
      <div>
        <label className="label" htmlFor={`${id}text`}>{tr`Testo`}</label>
        <textarea
          id={`${id}text`}
          className="input"
          maxLength={5000}
          placeholder={tr`Grazie del messaggio. Sono via fino al 7 gennaio; per le urgenze scrivi a…`}
          value={a.text}
          onChange={(e) => set({ text: e.target.value })}
        />
      </div>
      {accounts.length > 1 && (
        <div>
          <span className="label">{tr`Per quali caselle`}</span>
          <label className="check">
            <input
              type="checkbox"
              checked={all}
              onChange={(e) => set({ accounts: e.target.checked ? [] : accounts.map((x) => x.id) })}
            />{' '}
            {tr`Tutte le caselle`}
          </label>
          {!all &&
            accounts.map((x) => (
              <label key={x.id} className="check">
                <input
                  type="checkbox"
                  checked={a.accounts.includes(x.id)}
                  onChange={(e) =>
                    set({ accounts: e.target.checked ? [...a.accounts, x.id] : a.accounts.filter((y) => y !== x.id) })
                  }
                />{' '}
                {x.name}
              </label>
            ))}
        </div>
      )}
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
      <div className="signature-tools">
        <button className="btn primary" disabled={state === 'busy'}>
          <Save size={16} /> {tr`Salva`}
        </button>
        {state === 'saved' && <span role="status" className="muted">{tr`Salvata§risposta`}</span>}
      </div>
    </form>
  );
}
