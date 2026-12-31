import { Columns2, Columns3 } from 'lucide-react';
import { changeColumns, showsColumnsButton, useColumns, useDefaultColumns } from '../columns';
import { tr } from '../../core/language';

/** With three columns, on a computer: hides the list next to the message, or brings it back. With two there is nothing to choose: closing the message shows the list. */
export function ColumnsButton({ inMessage = false }: { inMessage?: boolean }) {
  const columns = useColumns();
  const two = columns === 'due';
  if (useDefaultColumns() === 'due' || !showsColumnsButton(columns, inMessage)) return null;
  const name = two ? tr`Mostra l'elenco accanto al messaggio` : tr`Nascondi l'elenco accanto al messaggio`;
  return (
    <button type="button" className="icon-btn solo-largo" title={name} aria-label={name} onClick={changeColumns}>
      {two ? <Columns3 size={18} /> : <Columns2 size={18} />}
    </button>
  );
}
