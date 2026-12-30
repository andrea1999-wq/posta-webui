import { Hourglass } from 'lucide-react';
import { scegli } from '../../core/dialogs';
import { tr } from '../../core/language';
import { DAYS, daysName } from '../waiting';

/** While writing: after how many days without an answer to be told. */
export function WaitMenu({ days, onPick }: { days: number; onPick: (days: number) => void }) {
  const choose = async () => {
    const n = await scegli(tr`Avvisarti se nessuno risponde entro…`, [...DAYS.map((d) => ({ valore: d, testo: daysName(d) })), { valore: 0, testo: tr`Non avvisarmi` }]);
    if (n !== null) onPick(n);
  };
  return <button type="button" className={`icon-btn ${days ? 'active' : ''}`} aria-pressed={days > 0} title={days ? tr`Aspetto risposta: ${daysName(days)}` : tr`Aspetto risposta`} onClick={() => void choose()}><Hourglass size={17} /></button>;
}
