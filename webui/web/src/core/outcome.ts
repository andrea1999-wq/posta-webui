import { tr } from './language';

type Done = 'archive' | 'delete' | 'forever' | 'move' | 'snooze' | 'unsnooze' | 'update';

/**
 * What happened to the messages: "Conversation archived", "3 messages archived".
 * Whole sentences and not pieces to glue, because each language makes them agree its own way.
 */
export function outcome(done: Done, n: number, conversations: boolean, where = ''): string {
  const pick = (message: string, conversation: string, messages: string, more: string) =>
    n === 1 ? (conversations ? conversation : message) : conversations ? more : messages;
  switch (done) {
    case 'archive':
      return pick(
        tr`Messaggio archiviato`,
        tr`Conversazione archiviata`,
        tr`${n} messaggi archiviati`,
        tr`${n} conversazioni archiviate`,
      );
    case 'delete':
      return pick(
        tr`Messaggio nel cestino`,
        tr`Conversazione nel cestino`,
        tr`${n} messaggi nel cestino`,
        tr`${n} conversazioni nel cestino`,
      );
    case 'forever':
      return pick(
        tr`Messaggio eliminato per sempre`,
        tr`Conversazione eliminata per sempre`,
        tr`${n} messaggi eliminati per sempre`,
        tr`${n} conversazioni eliminate per sempre`,
      );
    case 'move':
      return pick(
        tr`Messaggio spostato in ${where}`,
        tr`Conversazione spostata in ${where}`,
        tr`${n} messaggi spostati in ${where}`,
        tr`${n} conversazioni spostate in ${where}`,
      );
    case 'snooze':
      return pick(
        tr`Messaggio posticipato: ${where}`,
        tr`Conversazione posticipata: ${where}`,
        tr`${n} messaggi posticipati: ${where}`,
        tr`${n} conversazioni posticipate: ${where}`,
      );
    case 'unsnooze':
      return pick(
        tr`Messaggio di nuovo in arrivo`,
        tr`Conversazione di nuovo in arrivo`,
        tr`${n} messaggi di nuovo in arrivo`,
        tr`${n} conversazioni di nuovo in arrivo`,
      );
    case 'update':
      return pick(
        tr`Messaggio aggiornato`,
        tr`Conversazione aggiornata`,
        tr`${n} messaggi aggiornati`,
        tr`${n} conversazioni aggiornate`,
      );
  }
}
