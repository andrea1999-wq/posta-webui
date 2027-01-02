/**
 * The filters one can type in the search field ("da:anna@example.com oggetto:ciao"), in the three languages together.
 * The server is the one that reads them (server/src/mail/query.rs, same words): here they only become buttons, on or off.
 */
export type Filter = 'casella' | 'da' | 'a' | 'oggetto' | 'allegati' | 'nonletti' | 'stella' | 'dopo' | 'prima';

const WORDS: Record<Filter, { keys: string; values?: string }> = {
  casella: { keys: 'casella|account|mailbox|postfach|konto' },
  da: { keys: 'da|from|von|mittente|sender|absender' },
  a: { keys: 'a|to|an|destinatario|recipient|empfänger' },
  oggetto: { keys: 'oggetto|subject|betreff' },
  allegati: { keys: 'ha|con|has|with|hat|mit', values: 'allegat[oi]|attachments?|anhang|anhänge' },
  nonletti: { keys: 'è|e|is|ist', values: 'non-?lett[oaie]|da-?leggere|unread|ungelesen' },
  stella: {
    keys: 'è|e|is|ist',
    values: 'contrassegnat[oaie]|stella|importante|starred|flagged|important|markiert|wichtig',
  },
  dopo: { keys: 'dopo|after|since|nach|seit' },
  prima: { keys: 'prima|before|vor' },
};
/** How each one is written by the buttons, in the language of the interface. */
const WRITTEN: Record<'it' | 'en' | 'de', Record<Filter, string>> = {
  it: {
    casella: 'casella:',
    da: 'da:',
    a: 'a:',
    oggetto: 'oggetto:',
    allegati: 'ha:allegato',
    nonletti: 'è:nonletto',
    stella: 'è:contrassegnata',
    dopo: 'dopo:',
    prima: 'prima:',
  },
  en: {
    casella: 'mailbox:',
    da: 'from:',
    a: 'to:',
    oggetto: 'subject:',
    allegati: 'has:attachment',
    nonletti: 'is:unread',
    stella: 'is:starred',
    dopo: 'after:',
    prima: 'before:',
  },
  de: {
    casella: 'postfach:',
    da: 'von:',
    a: 'an:',
    oggetto: 'betreff:',
    allegati: 'hat:anhang',
    nonletti: 'ist:ungelesen',
    stella: 'ist:markiert',
    dopo: 'nach:',
    prima: 'vor:',
  },
};
const search = (f: Filter) =>
  new RegExp(
    `(^|\\s)(?:${WORDS[f].keys})\\s*:\\s*${WORDS[f].values ? `(${WORDS[f].values})(?=\\s|$)` : '("[^"]*"?|[^\\s"]+)'}`,
    'iu',
  );

/** What this filter is set to, or null. */
export const valueAt = (q: string, f: Filter): string | null =>
  search(f).exec(q)?.[2]?.replace(/"/g, '').trim() || null;
export const written = (f: Filter, language: string): string => (WRITTEN[language as 'it'] ?? WRITTEN.it)[f];
/** The search without this filter. */
export const without = (q: string, f: Filter): string => q.replace(search(f), '$1').replace(/\s+/g, ' ').trim();
/** A filter with nothing after it yet: "da:". */
const HALF_DONE = new RegExp(
  `(^|\\s)(?:${Object.values(WORDS)
    .filter((p) => !p.values)
    .map((p) => p.keys)
    .join('|')})\\s*:\\s*$`,
  'iu',
);
/** The search with this filter set: `value` only for those that take one. With an empty value it's left to be completed. */
export function including(q: string, f: Filter, language: string, value = ''): string {
  const v = value.includes(' ') ? `"${value}"` : value;
  // One left halfway would swallow the new one: "da: oggetto:".
  const rest = without(q.replace(HALF_DONE, '$1'), f);
  return `${rest}${rest && ' '}${written(f, language)}${v}`;
}
/** 2026-12-01, 1/12/2026 or 1.12.26, as the server reads them (mail/query.rs). */
export function dayOf(s: string | null): number | null {
  const a = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s ?? ''),
    b = /^(\d{1,2})[./-](\d{1,2})[./-](\d{2}|\d{4})$/.exec(s ?? '');
  const [y, m, d] = a
    ? [+a[1]!, +a[2]!, +a[3]!]
    : b
      ? [+b[3]! + (b[3]!.length === 2 ? 2000 : 0), +b[2]!, +b[1]!]
      : [0, 0, 0];
  const t = new Date(y, m - 1, d);
  return y && t.getMonth() === m - 1 && t.getDate() === d ? t.getTime() : null;
}
/** "dopo:" set to a day later than "prima:": no message can match. */
export function datesReversed(q: string): boolean {
  const [after, before] = [dayOf(valueAt(q, 'dopo')), dayOf(valueAt(q, 'prima'))];
  return after !== null && before !== null && after > before;
}
/** The same search with the two days exchanged. */
export const datesSwapped = (q: string, language: string): string =>
  including(
    including(q, 'dopo', language, valueAt(q, 'prima') ?? ''),
    'prima',
    language,
    valueAt(q, 'dopo') ?? '',
  );
const PERSON = new RegExp(`(^|\\s)(${WORDS.da.keys}|${WORDS.a.keys}|cc)(\\s*:\\s*)"?([^\\s":]*)$`, 'iu');
/** What one is typing, for the suggestions: the person after "da:", or everything. */
export function isTyping(q: string): { text: string; person: boolean } {
  const m = PERSON.exec(q);
  return m ? { text: m[4]!, person: true } : { text: q.trim(), person: false };
}
/** A contact was chosen: it completes the filter being typed, or becomes the search. */
export const withPerson = (q: string, address: string): string =>
  PERSON.test(q) ? q.replace(PERSON, (_, before: string, k: string) => `${before}${k}:${address}`) : address;

const MAILBOX = new RegExp(`(^|\\s)(${WORDS.casella.keys})(\\s*:\\s*)"?([^\\s":]*)$`, 'iu');
/** What is written after "casella:" while choosing one, or null. */
export const isChoosing = (q: string): string | null => MAILBOX.exec(q)?.[4] ?? null;
/** The mailbox was chosen. The space after it ends the choice: one goes on with the rest of the search. */
export const withMailbox = (q: string, address: string): string =>
  q.replace(MAILBOX, (_, before: string, k: string) => `${before}${k}:${address} `);
/** Mailboxes whose address or name contains it. */
export const mailboxesWith = <T extends { name: string; email: string }>(l: T[], text: string): T[] =>
  l.filter((a) => [a.name, a.email].some((x) => foldAccents(x).includes(foldAccents(text))));

const foldAccents = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
/** Latest searches that match what is being typed: those that start like it first. */
export function recentFor(l: string[], q: string, howMany: number): string[] {
  const t = foldAccents(q.trim());
  if (!t) return l;
  const matches = l.filter((x) => foldAccents(x).includes(t) && foldAccents(x) !== t);
  return [
    ...matches.filter((x) => foldAccents(x).startsWith(t)),
    ...matches.filter((x) => !foldAccents(x).startsWith(t)),
  ].slice(0, howMany);
}
