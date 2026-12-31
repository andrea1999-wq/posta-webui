import { Check, CircleHelp, Clock, X } from 'lucide-react';
import type { ReactNode } from 'react';
import type { Guest } from '../../../../shared/types';
import { tr } from '../../core/language';

const STATES: Record<Guest['state'], { icon: ReactNode; name: string }> = {
  accepted: { icon: <Check size={15} />, name: tr`Ci sarà` },
  declined: { icon: <X size={15} />, name: tr`Non ci sarà` },
  tentative: { icon: <CircleHelp size={15} />, name: tr`Forse` },
  waiting: { icon: <Clock size={15} />, name: tr`Non ha ancora risposto` },
};

/** Who was invited and what they answered. `organizer`: when it's someone else. */
export function Guests({ guests, organizer }: { guests: Guest[]; organizer: string | null }) {
  return (
    <div>
      <span className="label">{tr`Risposte`}</span>
      <div className="invitati">
        {guests.map((g) => (
          <div key={g.address} className={`invitato ${g.state}`} title={g.address}>
            {STATES[g.state].icon} <span className="grow">{g.name || g.address}</span>{' '}
            <span className="muted">{STATES[g.state].name}</span>
          </div>
        ))}
      </div>
      {organizer && <div className="hint">{tr`Organizza ${organizer}`}</div>}
    </div>
  );
}
