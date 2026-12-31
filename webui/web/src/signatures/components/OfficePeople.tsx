import { FileUp, Pencil, Plus, Trash2 } from 'lucide-react';
import { useRef, useState } from 'react';
import type { OfficeField, OfficePeople } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { OFFICE_FIELDS, peopleFrom, useOfficeChanges } from '../office';

type Details = Partial<Record<OfficeField, string>>;

/** The details that go in the signatures for everybody, by address: typed here, or from a file. */
export function OfficePeopleList({ people }: { people: OfficePeople }) {
  const changes = useOfficeChanges();
  const picker = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState<{ was: string; email: string; details: Details } | null>(null);
  const [error, setError] = useState('');
  const [done, setDone] = useState('');
  const save = async (next: OfficePeople) => {
    setError('');
    setDone('');
    try {
      await changes.people(next);
      return true;
    } catch (err) {
      setError((err as Error).message);
      return false;
    }
  };
  const read = async (f: File) => {
    const found = peopleFrom(await f.text());
    if (!found) return setError(tr`Nel file non trovo la colonna con gli indirizzi: chiamala “email”.`);
    const n = Object.keys(found).length;
    // Whoever isn't in the file stays, and so do the details the file doesn't have.
    if (
      await save({
        ...people,
        ...Object.fromEntries(Object.entries(found).map(([k, d]) => [k, { ...people[k], ...d }])),
      })
    )
      setDone(n === 1 ? tr`Una persona letta dal file.` : tr`${n} persone lette dal file.`);
  };
  if (open) {
    const email = open.email.trim().toLowerCase();
    return (
      <form
        className="signature-panel"
        onSubmit={(e) => {
          e.preventDefault();
          const { [open.was]: _, ...others } = people;
          void save({ ...others, [email]: open.details }).then((ok) => ok && setOpen(null));
        }}
      >
        <input
          className="input"
          type="email"
          required
          autoFocus
          aria-label={tr`Email`}
          placeholder="anna@example.com"
          value={open.email}
          onChange={(e) => setOpen({ ...open, email: e.target.value })}
        />
        <div className="grid2">
          {OFFICE_FIELDS.map(([k, label]) => (
            <input
              key={k}
              className="input"
              aria-label={label}
              placeholder={label}
              maxLength={300}
              value={open.details[k] ?? ''}
              onChange={(e) => setOpen({ ...open, details: { ...open.details, [k]: e.target.value } })}
            />
          ))}
        </div>
        <div className="signature-tools">
          <button className="btn primary">{tr`Salva`}</button>
          <button type="button" className="btn ghost" onClick={() => setOpen(null)}>{tr`Annulla`}</button>
        </div>
        {error && (
          <div role="alert" className="error-text">
            {error}
          </div>
        )}
      </form>
    );
  }
  const list = Object.entries(people);
  return (
    <div>
      <div className="hint">{tr`I dati che entrano nelle firme per tutti. Per chi non è in elenco si usano il nome e l’indirizzo della sua casella.`}</div>
      {list.length > 0 && (
        <ul className="signature-list">
          {list.map(([email, d]) => (
            <li key={email}>
              <div className="signature-head">
                <span className="grow">
                  <b>{d.name || email}</b>
                  <span className="sub">
                    {[d.name && email, d.role, d.department, d.phone].filter(Boolean).join(' · ')}
                  </span>
                </span>
                <button
                  type="button"
                  className="icon-btn"
                  title={tr`Modifica`}
                  onClick={() => setOpen({ was: email, email, details: d })}
                >
                  <Pencil size={16} />
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  title={tr`Elimina`}
                  onClick={() =>
                    void confirm(tr`Eliminare “${d.name || email}”?`, tr`Elimina`, { danger: true }).then((yes) => {
                      const { [email]: _, ...others } = people;
                      if (yes) void save(others);
                    })
                  }
                >
                  <Trash2 size={16} />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      <div className="signature-tools">
        <button type="button" className="btn primary" onClick={() => setOpen({ was: '', email: '', details: {} })}>
          <Plus size={16} /> {tr`Aggiungi una persona`}
        </button>
        <button type="button" className="btn" onClick={() => picker.current?.click()}>
          <FileUp size={16} /> {tr`Leggi da un file CSV`}
        </button>
        <input
          ref={picker}
          type="file"
          accept=".csv,text/csv,text/plain"
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = '';
            if (f) void read(f);
          }}
        />
      </div>
      <div className="hint">{tr`Va bene l’esportazione degli utenti di Microsoft 365 o di Google, o un foglio con le colonne email, nome, ruolo, reparto, azienda, telefono, cellulare, sito e indirizzo.`}</div>
      {done && (
        <div role="status" className="hint">
          {done}
        </div>
      )}
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
    </div>
  );
}
