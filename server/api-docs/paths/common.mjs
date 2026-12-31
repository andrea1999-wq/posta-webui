// What more than one address uses.
import { d, S, I, single, ref, o } from '../schemas.mjs';

export const OK = ref('Ok');
export const provider = { provider: d(single('google', 'microsoft'), 'Il servizio.', 'The service.') };
export const id = (it, en) => ({ id: d(S, it, en) });
/** Which message, in the address. */
export const REF = {
  accountId: d(S, 'Id della casella.', 'Mailbox id.'),
  folder: d({ type: 'string', example: 'INBOX' }, '`path` della cartella.', '`path` of the folder.'),
  uid: { type: 'integer', minimum: 1 },
  uidValidity: S,
};
export const WHICH = {
  ...REF,
  'index?': d(I, 'Numero dell’allegato (`index` nel messaggio).', 'Attachment number (`index` in the message).'),
  'part?': d(S, 'Oppure la sua parte (`part`), per i messaggi grandi.', 'Or its part (`part`), for large messages.'),
  'inside?': d(
    { type: 'string', example: '0.2' },
    'La strada fino a un allegato dentro un messaggio allegato.',
    'The way down to an attachment of an attached message.',
  ),
};
export const FLAG = (it, en) => d(single('1'), it, en);
export const ZONE = { type: 'string', example: 'Europe/Rome' };
/** The .ics of a message, in the body. */
export const INVITE = o({ ...WHICH, tz: ZONE });
