/**
 * The filters one can type in the search field ("da:anna@example.com oggetto:ciao"), in the three languages together.
 * The server is the one that reads them (server/src/query.rs, same words): here they only become buttons, on or off.
 */
export type Filtro = 'da' | 'a' | 'oggetto' | 'allegati' | 'nonletti' | 'stella' | 'dopo' | 'prima';

const PAROLE: Record<Filtro, { chiavi: string; valori?: string }> = {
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
  it: { da: 'da:', a: 'a:', oggetto: 'oggetto:', allegati: 'ha:allegato', nonletti: 'è:nonletto', stella: 'è:contrassegnata', dopo: 'dopo:', prima: 'prima:' },
  en: { da: 'from:', a: 'to:', oggetto: 'subject:', allegati: 'has:attachment', nonletti: 'is:unread', stella: 'is:starred', dopo: 'after:', prima: 'before:' },
  de: { da: 'von:', a: 'an:', oggetto: 'betreff:', allegati: 'hat:anhang', nonletti: 'ist:ungelesen', stella: 'ist:markiert', dopo: 'nach:', prima: 'vor:' },
};
const cerca = (f: Filtro) => new RegExp(`(^|\\s)(?:${PAROLE[f].chiavi})\\s*:\\s*${PAROLE[f].valori ? `(${PAROLE[f].valori})(?=\\s|$)` : '("[^"]*"?|[^\\s"]+)'}`, 'iu');

/** What this filter is set to, or null. */
export const valoreDi = (q: string, f: Filtro): string | null => cerca(f).exec(q)?.[2]?.replace(/"/g, '').trim() || null;
export const scritto = (f: Filtro, lingua: string): string => (SCRITTI[lingua as 'it'] ?? SCRITTI.it)[f];
/** The search without this filter. */
export const senza = (q: string, f: Filtro): string => q.replace(cerca(f), '$1').replace(/\s+/g, ' ').trim();
/** The search with this filter set: `valore` only for those that take one. With an empty value it's left to be completed. */
export function con(q: string, f: Filtro, lingua: string, valore = ''): string {
  const v = valore.includes(' ') ? `"${valore}"` : valore;
  const resto = senza(q, f);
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

const piana = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
/** Latest searches that match what is being typed: those that start like it first. */
export function recentiPer(l: string[], q: string, quante: number): string[] {
  const t = piana(q.trim());
  if (!t) return l;
  const buone = l.filter((x) => piana(x).includes(t) && piana(x) !== t);
  return [...buone.filter((x) => piana(x).startsWith(t)), ...buone.filter((x) => !piana(x).startsWith(t))].slice(0, quante);
}
