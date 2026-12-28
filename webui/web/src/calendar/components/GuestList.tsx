import { Check, CircleHelp, Clock, X } from 'lucide-react';
import type { ReactNode } from 'react';
import type { Guest } from '../../../../shared/types';
import { tr } from '../../core/language';

const STATI: Record<Guest['state'], { icona: ReactNode; nome: string }> = {
  accepted: { icona: <Check size={15} />, nome: tr`Ci sarà` },
  declined: { icona: <X size={15} />, nome: tr`Non ci sarà` },
  tentative: { icona: <CircleHelp size={15} />, nome: tr`Forse` },
  waiting: { icona: <Clock size={15} />, nome: tr`Non ha ancora risposto` },
};

/** Who was invited and what they answered. `organizer`: when it's someone else. */
export function Invitati({ guests, organizer }: { guests: Guest[]; organizer: string | null }) {
  return (
    <div>
      <span className="label">{tr`Risposte`}</span>
      <div className="invitati">
        {guests.map((g) => (
          <div key={g.address} className={`invitato ${g.state}`} title={g.address}>
            {STATI[g.state].icona} <span className="grow">{g.name || g.address}</span> <span className="muted">{STATI[g.state].nome}</span>
          </div>
        ))}
      </div>
      {organizer && <div className="hint">{tr`Organizza ${organizer}`}</div>}
    </div>
  );
}
