import { Bell, X } from 'lucide-react';
import { MAX_PROMEMORIA, nomePromemoria, promemoriaOfferti } from '../reminders';
import { tr } from '../../core/language';

/** Reminders to take off and add: of an event, or the usual ones in the settings. */
export function Promemoria({ nome = tr`Promemoria`, allDay, value, onChange }: { nome?: string; allDay: boolean; value: number[]; onChange: (l: number[]) => void }) {
  const liberi = promemoriaOfferti(allDay).filter((n) => !value.includes(n));
  return (
    <div>
      <label className="label">{nome}</label>
      <div className="promemoria">
        {value.map((n) => (
          <button type="button" key={n} className="btn" title={tr`Togli`} aria-label={tr`Togli: ${nomePromemoria(n, allDay)}`} onClick={() => onChange(value.filter((x) => x !== n))}>
            <Bell size={14} /> {nomePromemoria(n, allDay)} <X size={14} />
          </button>
        ))}
        {value.length < MAX_PROMEMORIA && (
          <select className="select" aria-label={`${nome}: ${tr`Aggiungi un promemoria`}`} value="" onChange={(e) => onChange([...value, Number(e.target.value)].sort((a, b) => a - b))}>
            <option value="" disabled>{value.length ? tr`Aggiungine un altro…` : tr`Nessuno: aggiungine uno…`}</option>
            {liberi.map((n) => <option key={n} value={n}>{nomePromemoria(n, allDay)}</option>)}
          </select>
        )}
      </div>
    </div>
  );
}
