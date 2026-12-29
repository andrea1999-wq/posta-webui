import type { Address } from '../../../shared/types';

/** Splits a recipients field at commas and semicolons, but not inside "quotes" or <angle brackets>. */
export function dividi(testo: string): string[] {
  const l: string[] = [];
  let ora = '';
  let virgolette = false;
  let angolo = false;
  for (let i = 0; i < testo.length; i++) {
    const c = testo[i]!;
    if (virgolette && c === '\\') {
      ora += c + (testo[++i] ?? '');
      continue;
    }
    if (c === '"' && !angolo) virgolette = !virgolette;
    else if (!virgolette && c === '<') angolo = true;
    else if (!virgolette && c === '>') angolo = false;
    if ((c === ',' || c === ';' || c === '\n') && !virgolette && !angolo) {
      l.push(ora);
      ora = '';
    } else ora += c;
  }
  l.push(ora);
  return l;
}
export const indirizzi = (testo: string): string[] => dividi(testo).map((x) => x.trim()).filter(Boolean);

/** `Anna <anna@example.com>` or just the address. */
export function leggiIndirizzo(s: string): Address {
  const m = /^\s*(.*?)\s*<([^<>]*)>\s*$/s.exec(s);
  if (!m) return { name: '', address: s.trim() };
  const nome = m[1]!;
  return { name: /^".*"$/s.test(nome) ? nome.slice(1, -1).replace(/\\(.)/gs, '$1') : nome, address: m[2]!.trim() };
}
/** A space after a whole address closes it, as a comma does; inside a name it stays a space. */
export const chiusoDaSpazio = (testo: string) => /\s$/.test(testo) && sembraValido(leggiIndirizzo(testo).address);
export const sembraValido = (indirizzo: string) => /^[^\s@<>,;"]+@[^\s@<>,;"]+$/.test(indirizzo);
