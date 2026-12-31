import { Bell, X } from 'lucide-react';
import { MAX_REMINDERS, reminderName, offeredReminders } from '../reminders';
import { tr } from '../../core/language';

/** Reminders to take off and add: of an event, or the usual ones in the settings. */
export function Reminders({
  name = tr`Promemoria`,
  allDay,
  value,
  onChange,
}: {
  name?: string;
  allDay: boolean;
  value: number[];
  onChange: (l: number[]) => void;
}) {
  const available = offeredReminders(allDay).filter((n) => !value.includes(n));
  return (
    <div>
      <label className="label">{name}</label>
      <div className="promemoria">
        {value.map((n) => (
          <button
            type="button"
            key={n}
            className="btn"
            title={tr`Togli`}
            aria-label={tr`Togli: ${reminderName(n, allDay)}`}
            onClick={() => onChange(value.filter((x) => x !== n))}
          >
            <Bell size={14} /> {reminderName(n, allDay)} <X size={14} />
          </button>
        ))}
        {value.length < MAX_REMINDERS && (
          <select
            className="select"
            aria-label={`${name}: ${tr`Aggiungi un promemoria`}`}
            value=""
            onChange={(e) => onChange([...value, Number(e.target.value)].sort((a, b) => a - b))}
          >
            <option value="" disabled>
              {value.length ? tr`Aggiungine un altro…` : tr`Nessuno: aggiungine uno…`}
            </option>
            {available.map((n) => (
              <option key={n} value={n}>
                {reminderName(n, allDay)}
              </option>
            ))}
          </select>
        )}
      </div>
    </div>
  );
}
