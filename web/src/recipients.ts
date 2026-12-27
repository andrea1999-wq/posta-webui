const COMPLETO = /^[^\s@<>()",;:]+@[^\s@<>()",;:]+\.[^\s@<>()",;:]+$/;

/**
 * Recipients being typed or pasted: after a complete address a space, a new line or a semicolon separates like a comma.
 * Names stay whole ("Mario Rossi <mario@…>"), also those in quotes. As in the app (Scrivi.kt) and on the server (compose.rs).
 */
export function separateRecipients(s: string): string {
  let out = '';
  let pezzo = '';
  let virgolette = false;
  let angolo = false;
  for (let i = 0; i < s.length; i++) {
    const c = s[i]!;
    if (c === '"') virgolette = !virgolette;
    else if (c === '<' && !virgolette) angolo = true;
    else if (c === '>' && !virgolette) angolo = false;
    if (!virgolette && !angolo) {
      if (c === ',' || c === ';') {
        out += ',';
        pezzo = '';
        continue;
      }
      const p = pezzo.trim();
      if (/\s/.test(c) && (COMPLETO.test(p) || /<[^<>]+>$/.test(p))) {
        let j = i;
        while (j < s.length && /\s/.test(s[j]!)) j++;
        // An address can also be the name: "a@example.com <a@example.com>".
        if (j === s.length || !'<,;'.includes(s[j]!)) {
          out += ', ';
          pezzo = '';
          i = j - 1;
          continue;
        }
      }
    }
    out += c;
    pezzo += c;
  }
  return out;
}
