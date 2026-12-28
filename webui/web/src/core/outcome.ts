import { tr } from './language';

type Fatto = 'archive' | 'delete' | 'forever' | 'move' | 'snooze' | 'unsnooze' | 'update';

/**
 * What happened to the messages: "Conversation archived", "3 messages archived".
 * Whole sentences and not pieces to glue, because each language makes them agree its own way.
 */
export function esito(fatto: Fatto, n: number, conversazioni: boolean, dove = ''): string {
  const scegli = (messaggio: string, conversazione: string, messaggi: string, piu: string) =>
    n === 1 ? (conversazioni ? conversazione : messaggio) : conversazioni ? piu : messaggi;
  switch (fatto) {
    case 'archive':
      return scegli(tr`Messaggio archiviato`, tr`Conversazione archiviata`, tr`${n} messaggi archiviati`, tr`${n} conversazioni archiviate`);
    case 'delete':
      return scegli(tr`Messaggio nel cestino`, tr`Conversazione nel cestino`, tr`${n} messaggi nel cestino`, tr`${n} conversazioni nel cestino`);
    case 'forever':
      return scegli(tr`Messaggio eliminato per sempre`, tr`Conversazione eliminata per sempre`, tr`${n} messaggi eliminati per sempre`, tr`${n} conversazioni eliminate per sempre`);
    case 'move':
      return scegli(tr`Messaggio spostato in ${dove}`, tr`Conversazione spostata in ${dove}`, tr`${n} messaggi spostati in ${dove}`, tr`${n} conversazioni spostate in ${dove}`);
    case 'snooze':
      return scegli(tr`Messaggio posticipato: ${dove}`, tr`Conversazione posticipata: ${dove}`, tr`${n} messaggi posticipati: ${dove}`, tr`${n} conversazioni posticipate: ${dove}`);
    case 'unsnooze':
      return scegli(tr`Messaggio di nuovo in arrivo`, tr`Conversazione di nuovo in arrivo`, tr`${n} messaggi di nuovo in arrivo`, tr`${n} conversazioni di nuovo in arrivo`);
    case 'update':
      return scegli(tr`Messaggio aggiornato`, tr`Conversazione aggiornata`, tr`${n} messaggi aggiornati`, tr`${n} conversazioni aggiornate`);
  }
}
