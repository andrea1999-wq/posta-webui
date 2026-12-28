import { Columns2, Columns3 } from 'lucide-react';
import { cambiaColonne, tastoQui, useColonne, useColonneDiSerie } from '../columns';
import { tr } from '../../core/language';

/** With three columns, on a computer: hides the list next to the message, or brings it back. With two there is nothing to choose: closing the message shows the list. */
export function TastoColonne({ nelMessaggio = false }: { nelMessaggio?: boolean }) {
  const colonne = useColonne();
  const due = colonne === 'due';
  if (useColonneDiSerie() === 'due' || !tastoQui(colonne, nelMessaggio)) return null;
  const nome = due ? tr`Mostra l'elenco accanto al messaggio` : tr`Nascondi l'elenco accanto al messaggio`;
  return (
    <button type="button" className="icon-btn solo-largo" title={nome} aria-label={nome} onClick={cambiaColonne}>
      {due ? <Columns3 size={18} /> : <Columns2 size={18} />}
    </button>
  );
}
