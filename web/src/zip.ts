/** Attachments all together: a ZIP with one folder inside, named after the message. */

/** Names Windows keeps for itself, whatever comes after the first dot. */
const RISERVATI = /^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³])(\.|$)/i;
const byte = new TextEncoder();
/** Counted in bytes, because Linux and Android do: a name full of emoji is longer than it looks. Never half a character. */
function accorcia(s: string, max: number): string {
  let o = '';
  let n = 0;
  for (const c of s) {
    n += byte.encode(c).length;
    if (n > max) break;
    o += c;
  }
  return o;
}
/** A name every system accepts; empty when nothing is left of it. The apps do the same: app/src/downloads.rs, LettorePdf.kt. */
export function nomeSicuro(s: string, max = 120): string {
  const pulito = s
    .normalize('NFC')
    .replace(/[\p{Cc}\s]+/gu, ' ')
    // Invisible, or turning the text around: a name must be what it looks like. Joined emoji come apart, and stay readable.
    .replace(/[\p{Cf}\p{Cs}\p{Co}]/gu, '')
    .replace(/ *: +/g, ' - ')
    .replace(/[/\\|:]/g, '-')
    .replace(/[<>"?*]/g, '')
    .replace(/ {2,}/g, ' ');
  const corto = accorcia(pulito.replace(/^[ .]+/, ''), max).replace(/[ .]+$/, '');
  return RISERVATI.test(corto) ? `_${corto}` : corto;
}
/** As above, but the extension stays: it says what opens the file. */
export function nomeFile(s: string, max = 150): string {
  const n = nomeSicuro(s, 4000);
  const est = /\.[^. ]{1,10}$/.exec(n)?.[0] ?? '';
  return est && est !== n ? nomeSicuro(accorcia(n.slice(0, -est.length), max - byte.encode(est).length)) + est : nomeSicuro(n, max);
}
/** Two attachments with the same name both stay. Windows doesn't tell upper from lower case. */
export function nomiDiversi(nomi: string[], senza: string): string[] {
  const usati = new Set<string>();
  return nomi.map((x) => {
    const n = nomeFile(x) || senza;
    const punto = n.lastIndexOf('.') > 0 ? n.lastIndexOf('.') : n.length;
    let libero = n;
    for (let i = 2; usati.has(libero.toLowerCase()); i++) libero = `${n.slice(0, punto)} (${i})${n.slice(punto)}`;
    usati.add(libero.toLowerCase());
    return libero;
  });
}

const TAVOLA = Uint32Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c;
});
export function crc32(b: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < b.length; i++) c = TAVOLA[(c ^ b[i]!) & 255]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
/** Without compressing: attachments almost always are already, and it takes no time. */
export function creaZip(file: { nome: string; dati: Uint8Array<ArrayBuffer> }[], ora = new Date()): Blob {
  const pezzi: Uint8Array<ArrayBuffer>[] = [];
  const indice: Uint8Array<ArrayBuffer>[] = [];
  const giorno = ((Math.max(ora.getFullYear(), 1980) - 1980) << 9) | ((ora.getMonth() + 1) << 5) | ora.getDate();
  const tempo = (ora.getHours() << 11) | (ora.getMinutes() << 5) | (ora.getSeconds() >> 1);
  let dove = 0;
  let lungo = 0;
  for (const { nome, dati } of file) {
    const n = byte.encode(nome);
    const crc = crc32(dati);
    // The part the two headers share: version, UTF-8 names, stored, when, check and sizes.
    const comune = (v: DataView, i: number) => {
      v.setUint16(i, 20, true);
      v.setUint16(i + 2, 0x0800, true);
      v.setUint16(i + 6, tempo, true);
      v.setUint16(i + 8, giorno, true);
      v.setUint32(i + 10, crc, true);
      v.setUint32(i + 14, dati.length, true);
      v.setUint32(i + 18, dati.length, true);
      v.setUint16(i + 22, n.length, true);
    };
    const testa = new Uint8Array(30 + n.length);
    const t = new DataView(testa.buffer);
    t.setUint32(0, 0x04034b50, true);
    comune(t, 4);
    testa.set(n, 30);
    const voce = new Uint8Array(46 + n.length);
    const v = new DataView(voce.buffer);
    v.setUint32(0, 0x02014b50, true);
    v.setUint16(4, 20, true);
    comune(v, 6);
    v.setUint32(42, dove, true);
    voce.set(n, 46);
    pezzi.push(testa, dati);
    indice.push(voce);
    dove += testa.length + dati.length;
    lungo += voce.length;
  }
  const fine = new Uint8Array(22);
  const f = new DataView(fine.buffer);
  f.setUint32(0, 0x06054b50, true);
  f.setUint16(8, file.length, true);
  f.setUint16(10, file.length, true);
  f.setUint32(12, lungo, true);
  f.setUint32(16, dove, true);
  return new Blob([...pezzi, ...indice, fine], { type: 'application/zip' });
}
