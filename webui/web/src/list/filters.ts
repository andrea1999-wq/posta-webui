/**
 * The filters one can type in the search field ("da:anna@example.com oggetto:ciao"), in the three languages together.
 * The server is the one that reads them (server/src/mail/query.rs, same words): here they only become buttons, on or off.
 */
export type Filtro = 'casella' | 'da' | 'a' | 'oggetto' | 'allegati' | 'nonletti' | 'stella' | 'dopo' | 'prima';

const PAROLE: Record<Filtro, { chiavi: string; valori?: string }> = {
  casella: { chiavi: 'casella|account|mailbox|postfach|konto' },
  da: { chiavi: 'da|from|von|mittente|sender|absender' },
  a: { chiavi: 'a|to|an|destinatario|recipient|empfänger' },
  oggetto: { chiavi: 'oggetto|subject|betreff' },
  allegati: { chiavi: 'ha|con|has|with|hat|mit', valori: 'allegat[oi]|attachments?|anhang|anhänge' },
  nonletti: { chiavi: 'è|e|is|ist', valori: 'non-?lett[oaie]|da-?leggere|unread|ungelesen' },
  stella: { chiavi: 'è|e|is|ist', valori: 'contrassegnat[oaie]|stella|importante|starred|flagged|important|markiert|wichtig' },
  dopo: { chiavi: 'dopo|after|since|nach|seit' },
  prima: { chiavi: 'prima|before|vor' },
};
/** How each one is written by the buttons, in the language of the interface. */
const SCRITTI: Record<'it' | 'en' | 'de', Record<Filtro, string>> = {
  it: { casella: 'casella:', da: 'da:', a: 'a:', oggetto: 'oggetto:', allegati: 'ha:allegato', nonletti: 'è:nonletto', stella: 'è:contrassegnata', dopo: 'dopo:', prima: 'prima:' },
  en: { casella: 'mailbox:', da: 'from:', a: 'to:', oggetto: 'subject:', allegati: 'has:attachment', nonletti: 'is:unread', stella: 'is:starred', dopo: 'after:', prima: 'before:' },
  de: { casella: 'postfach:', da: 'von:', a: 'an:', oggetto: 'betreff:', allegati: 'hat:anhang', nonletti: 'ist:ungelesen', stella: 'ist:markiert', dopo: 'nach:', prima: 'vor:' },
};
const cerca = (f: Filtro) => new RegExp(`(^|\\s)(?:${PAROLE[f].chiavi})\\s*:\\s*${PAROLE[f].valori ? `(${PAROLE[f].valori})(?=\\s|$)` : '("[^"]*"?|[^\\s"]+)'}`, 'iu');

/** What this filter is set to, or null. */
export const valoreDi = (q: string, f: Filtro): string | null => cerca(f).exec(q)?.[2]?.replace(/"/g, '').trim() || null;
export const scritto = (f: Filtro, lingua: string): string => (SCRITTI[lingua as 'it'] ?? SCRITTI.it)[f];
/** The search without this filter. */
export const senza = (q: string, f: Filtro): string => q.replace(cerca(f), '$1').replace(/\s+/g, ' ').trim();
/** A filter with nothing after it yet: "da:". */
const A_META = new RegExp(`(^|\\s)(?:${Object.values(PAROLE).filter((p) => !p.valori).map((p) => p.chiavi).join('|')})\\s*:\\s*$`, 'iu');
/** The search with this filter set: `valore` only for those that take one. With an empty value it's left to be completed. */
export function con(q: string, f: Filtro, lingua: string, valore = ''): string {
  const v = valore.includes(' ') ? `"${valore}"` : valore;
  // One left halfway would swallow the new one: "da: oggetto:".
  const resto = senza(q.replace(A_META, '$1'), f);
  return `${resto}${resto && ' '}${scritto(f, lingua)}${v}`;
}
const PERSONA = new RegExp(`(^|\\s)(${PAROLE.da.chiavi}|${PAROLE.a.chiavi}|cc)(\\s*:\\s*)"?([^\\s":]*)$`, 'iu');
/** What one is typing, for the suggestions: the person after "da:", or everything. */
export function staScrivendo(q: string): { testo: string; persona: boolean } {
  const m = PERSONA.exec(q);
  return m ? { testo: m[4]!, persona: true } : { testo: q.trim(), persona: false };
}
/** A contact was chosen: it completes the filter being typed, or becomes the search. */
export const conPersona = (q: string, indirizzo: string): string => (PERSONA.test(q) ? q.replace(PERSONA, (_, prima: string, k: string) => `${prima}${k}:${indirizzo}`) : indirizzo);

const CASELLA = new RegExp(`(^|\\s)(${PAROLE.casella.chiavi})(\\s*:\\s*)"?([^\\s":]*)$`, 'iu');
/** What is written after "casella:" while choosing one, or null. */
export const staScegliendo = (q: string): string | null => CASELLA.exec(q)?.[4] ?? null;
/** The mailbox was chosen. The space after it ends the choice: one goes on with the rest of the search. */
export const conCasella = (q: string, indirizzo: string): string => q.replace(CASELLA, (_, prima: string, k: string) => `${prima}${k}:${indirizzo} `);
/** Mailboxes whose address or name contains it. */
export const caselleCon = <T extends { name: string; email: string }>(l: T[], testo: string): T[] => l.filter((a) => [a.name, a.email].some((x) => piana(x).includes(piana(testo))));

const piana = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
/** Latest searches that match what is being typed: those that start like it first. */
export function recentiPer(l: string[], q: string, quante: number): string[] {
  const t = piana(q.trim());
  if (!t) return l;
  const buone = l.filter((x) => piana(x).includes(t) && piana(x) !== t);
  return [...buone.filter((x) => piana(x).startsWith(t)), ...buone.filter((x) => !piana(x).startsWith(t))].slice(0, quante);
}
