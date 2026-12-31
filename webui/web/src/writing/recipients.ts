import type { Address } from '../../../shared/types';

/** Splits a recipients field at commas and semicolons, but not inside "quotes" or <angle brackets>. */
export function split(text: string): string[] {
  const l: string[] = [];
  let current = '';
  let inQuotes = false;
  let corner = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i]!;
    if (inQuotes && c === '\\') {
      current += c + (text[++i] ?? '');
      continue;
    }
    if (c === '"' && !corner) inQuotes = !inQuotes;
    else if (!inQuotes && c === '<') corner = true;
    else if (!inQuotes && c === '>') corner = false;
    if ((c === ',' || c === ';' || c === '\n') && !inQuotes && !corner) {
      l.push(current);
      current = '';
    } else current += c;
  }
  l.push(current);
  return l;
}
export const addresses = (text: string): string[] =>
  split(text)
    .map((x) => x.trim())
    .filter(Boolean);

/** `Anna <anna@example.com>` or just the address. */
export function readAddress(s: string): Address {
  const m = /^\s*(.*?)\s*<([^<>]*)>\s*$/s.exec(s);
  if (!m) return { name: '', address: s.trim() };
  const name = m[1]!;
  return { name: /^".*"$/s.test(name) ? name.slice(1, -1).replace(/\\(.)/gs, '$1') : name, address: m[2]!.trim() };
}
/** A space after a whole address closes it, as a comma does; inside a name it stays a space. */
export const closedBySpace = (text: string) => /\s$/.test(text) && looksValid(readAddress(text).address);
export const looksValid = (address: string) => /^[^\s@<>,;"]+@[^\s@<>,;"]+$/.test(address);
