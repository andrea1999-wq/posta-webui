import { Volume2 } from 'lucide-react';
import type { Sound } from '../../../../shared/types';
import { tr } from '../../core/language';
import { isSound, playSound, SOUNDS } from '../../core/sounds';

/** The sound of a mailbox's new mail; chosen, it's heard at once. Empty: the one of the device. */
export function SoundPicker({
  id,
  value,
  name,
  onChange,
}: {
  id: string;
  value: Sound | '';
  /** What it's for, where no label says it. */ name?: string;
  onChange: (s: Sound | '') => void;
}) {
  return (
    <div className="notify-row">
      <select
        id={id}
        className="select grow"
        aria-label={name}
        value={value}
        onChange={(e) => {
          const s = isSound(e.target.value) ? e.target.value : '';
          if (s) void playSound(s);
          onChange(s);
        }}
      >
        <option value="">{tr`Quello del dispositivo`}</option>
        {SOUNDS.map(([k, label]) => (
          <option key={k} value={k}>
            {label}
          </option>
        ))}
      </select>
      <button
        type="button"
        className="icon-btn"
        disabled={!value || value === 'none'}
        title={tr`Ascolta`}
        aria-label={tr`Ascolta`}
        onClick={() => value && void playSound(value)}
      >
        <Volume2 size={16} />
      </button>
    </div>
  );
}
