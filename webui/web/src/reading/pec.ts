import type { AttachmentView, Pec } from '../../../shared/types';
import { tr } from '../core/language';

const GOOD = ['accettazione', 'avvenuta-consegna', 'presa-in-carico'];

/** The real message, to show in place of the provider's envelope. A receipt is read as it is. */
export const pecOriginal = (d: { pec?: Pec; attachments: AttachmentView[] }): AttachmentView | undefined =>
  d.pec && d.pec.kind !== 'receipt'
    ? d.attachments.find((a) => a.filename.toLowerCase() === 'postacert.eml')
    : undefined;

/** An anomaly, or a receipt that says it didn't arrive. */
export const pecTrouble = (p: Pec): boolean =>
  p.kind === 'anomaly' || (p.kind === 'receipt' && !GOOD.includes(p.receipt));

export function pecLabel(p: Pec): string {
  if (p.kind === 'message')
    return tr`Posta certificata (PEC): questo è il messaggio originale, dentro la busta del gestore.`;
  if (p.kind === 'anomaly') return tr`Busta di anomalia PEC: il messaggio non arriva da una casella certificata.`;
  switch (p.receipt) {
    case 'accettazione':
      return tr`Ricevuta PEC: il gestore ha accettato il messaggio.`;
    case 'avvenuta-consegna':
      return tr`Ricevuta PEC: il messaggio è stato consegnato.`;
    case 'presa-in-carico':
      return tr`Ricevuta PEC: il gestore del destinatario ha preso in carico il messaggio.`;
    case 'non-accettazione':
      return tr`Ricevuta PEC: il gestore non ha accettato il messaggio.`;
    case 'preavviso-errore-consegna':
      return tr`Ricevuta PEC: il messaggio non risulta ancora consegnato.`;
    case 'rilevazione-virus':
      return tr`Ricevuta PEC: il messaggio è stato fermato per un virus.`;
    default:
      return tr`Ricevuta PEC: il messaggio non è stato consegnato.`;
  }
}
