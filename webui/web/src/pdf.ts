/**
 * Makes a PDF from pages of our own (see print.ts), without the browser's print window. The browser itself draws
 * each sheet; an invisible layer of text on top lets one search, select and follow links.
 */

export interface Riquadro { x: number; y: number; w: number; h: number }
export interface Parola extends Riquadro { testo: string; /** Width in Helvetica at 1px, to stretch it to the real one. */ base: number }
export interface Foglio { jpeg: Uint8Array; larghi: number; alti: number; /** Page units per point. */ w: number; h: number; parole: Parola[]; link: (Riquadro & { url: string })[] }

const A4 = { w: 595.28, h: 841.89 };
/** Sheet width in CSS pixels, and white space above and below the text. */
const LARGO = 794;
const BORDO = 38;
const NITIDO = 2;

/** Where to cut a tall page: never through a line or a small picture, unless there's nothing else to do. */
export function tagli(alto: number, foglio: number, pieni: { su: number; giu: number }[]): number[] {
  const l = [0];
  const ordinati = pieni.filter((p) => p.giu - p.su < foglio * 0.6).sort((a, b) => b.su - a.su);
  for (let da = 0; da + foglio < alto; ) {
    let a = da + foglio;
    for (const p of ordinati) if (p.su < a && p.giu > a) a = p.su;
    if (a < da + foglio * 0.3) a = da + foglio;
    l.push(a);
    da = a;
  }
  return l;
}

const WIN = '€\u0081‚ƒ„…†‡ˆ‰Š‹Œ\u008dŽ\u008f\u0090‘’“”•–—˜™š›œ\u009džŸ';
/** A PDF string in the encoding of its built-in fonts; null if nothing of it can be written. */
export function stringaPdf(s: string): string | null {
  let bene = 0;
  let o = '';
  for (const c of s) {
    const n = c.codePointAt(0)!;
    const i = WIN.indexOf(c);
    const b = (n >= 32 && n < 127) || (n >= 160 && n < 256) ? n : i >= 0 ? 128 + i : 63;
    if (b !== 63 || c === '?') bene++;
    o += b === 40 || b === 41 || b === 92 ? `\\${String.fromCharCode(b)}` : b < 127 ? String.fromCharCode(b) : `\\${b.toString(8)}`;
  }
  return bene ? `(${o})` : null;
}
/** Text for the document's properties: any language. */
const unicode = (s: string) => `<FEFF${[...Array(s.length).keys()].map((i) => s.charCodeAt(i).toString(16).padStart(4, '0')).join('')}>`;
const n = (x: number) => String(Math.round(x * 100) / 100);

export function scriviPdf(fogli: Foglio[], titolo: string): Uint8Array<ArrayBuffer> {
  const pezzi: Uint8Array[] = [];
  const dove: number[] = [];
  let lungo = 0;
  const enc = new TextEncoder();
  const metti = (x: string | Uint8Array) => {
    const b = typeof x === 'string' ? enc.encode(x) : x;
    pezzi.push(b);
    lungo += b.length;
  };
  const oggetto = (id: number, testo: string, flusso?: Uint8Array) => {
    dove[id] = lungo;
    metti(`${id} 0 obj\n${testo}\n`);
    if (flusso) {
      metti('stream\n');
      metti(flusso);
      metti('\nendstream\n');
    }
    metti('endobj\n');
  };
  metti('%PDF-1.4\n');
  metti(new Uint8Array([37, 226, 227, 207, 211, 10]));
  oggetto(1, '<< /Type /Catalog /Pages 2 0 R >>');
  oggetto(2, `<< /Type /Pages /Count ${fogli.length} /Kids [${fogli.map((_, i) => `${5 + i * 3} 0 R`).join(' ')}] >>`);
  oggetto(3, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
  oggetto(4, `<< /Title ${unicode(titolo)} /Producer (Posta) >>`);
  fogli.forEach((f, i) => {
    const id = 5 + i * 3;
    const k = A4.w / f.w;
    const y = (v: number) => A4.h - v * k;
    const testo = f.parole.flatMap((p) => {
      const s = stringaPdf(p.testo);
      // The baseline is about a fifth up from the bottom of the line.
      return s && p.w > 0 && p.base > 0 ? [`${n((p.w / (p.base * p.h * 0.8)) * 100)} Tz /F1 ${n(p.h * 0.8 * k)} Tf 1 0 0 1 ${n(p.x * k)} ${n(y(p.y + p.h * 0.78))} Tm ${s} Tj`] : [];
    });
    const link = f.link.map((l) => `<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [${n(l.x * k)} ${n(y(l.y + l.h))} ${n((l.x + l.w) * k)} ${n(y(l.y))}] /A << /S /URI /URI ${stringaPdf(l.url)} >> >>`);
    oggetto(id, `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${A4.w} ${A4.h}] /Resources << /Font << /F1 3 0 R >> /XObject << /I ${id + 2} 0 R >> >> /Contents ${id + 1} 0 R${link.length ? ` /Annots [${link.join(' ')}]` : ''} >>`);
    const c = enc.encode(`q ${A4.w} 0 0 ${A4.h} 0 0 cm /I Do Q\nBT 3 Tr\n${testo.join('\n')}\nET`);
    oggetto(id + 1, `<< /Length ${c.length} >>`, c);
    oggetto(id + 2, `<< /Type /XObject /Subtype /Image /Width ${f.larghi} /Height ${f.alti} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${f.jpeg.length} >>`, f.jpeg);
  });
  const inizio = lungo;
  metti(`xref\n0 ${dove.length}\n0000000000 65535 f \n${dove.slice(1).map((d) => `${String(d).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size ${dove.length} /Root 1 0 R /Info 4 0 R >>\nstartxref\n${inizio}\n%%EOF\n`);
  const tutto = new Uint8Array(lungo);
  let p = 0;
  for (const b of pezzi) {
    tutto.set(b, p);
    p += b.length;
  }
  return tutto;
}

/** Line breaks and tabs would be dropped from the address, and with them those of plain-text messages. */
const indirizzoSvg = (s: string) => `data:image/svg+xml;charset=utf-8,${s.replace(/[%#\n\r\t]/g, (c) => encodeURIComponent(c))}`;

function apri(html: string): Promise<HTMLIFrameElement> {
  return new Promise((ok) => {
    const f = document.createElement('iframe');
    // No scripts, as everywhere: our origin only lets us measure it.
    f.setAttribute('sandbox', 'allow-same-origin');
    f.setAttribute('aria-hidden', 'true');
    f.setAttribute('scrolling', 'no');
    f.style.cssText = `position:fixed;left:-20000px;top:0;width:${LARGO}px;height:${foglioAlto(LARGO)}px;border:0;visibility:hidden`;
    f.onload = () => ok(f);
    f.srcdoc = html;
    document.body.appendChild(f);
  });
}
const foglioAlto = (largo: number) => Math.round((largo * A4.h) / A4.w);

async function disegna(html: string, tela: HTMLCanvasElement): Promise<Foglio[]> {
  const f = await apri(html);
  try {
    const d = f.contentDocument!;
    // Messages wider than the sheet get smaller, instead of being cut.
    const w = Math.min(2000, Math.max(LARGO, d.documentElement.scrollWidth, d.body.scrollWidth));
    const h = foglioAlto(w);
    f.style.width = `${w}px`;
    f.style.height = `${h}px`;
    const bordo = Math.round((BORDO * w) / LARGO);
    const utile = h - bordo * 2;
    await new Promise((ok) => setTimeout(ok, 0));
    const alto = Math.max(1, Math.ceil(d.body.getBoundingClientRect().bottom), d.body.scrollHeight);

    const penna = tela.getContext('2d', { willReadFrequently: false })!;
    penna.font = '100px Helvetica, Arial, sans-serif';
    const parole: Parola[] = [];
    const giro = d.createTreeWalker(d.body, NodeFilter.SHOW_TEXT);
    const r = d.createRange();
    for (let t = giro.nextNode(); t; t = giro.nextNode()) {
      const p = t.parentElement;
      if (!p || /^(style|script|title)$/i.test(p.tagName) || !t.nodeValue!.trim()) continue;
      for (const m of t.nodeValue!.matchAll(/\S+/g)) {
        r.setStart(t, m.index);
        r.setEnd(t, m.index + m[0].length);
        const q = r.getClientRects()[0];
        if (q && q.width > 0 && q.height > 1) parole.push({ testo: m[0], x: q.left, y: q.top, w: q.width, h: q.height, base: penna.measureText(m[0]).width / 100 });
      }
    }
    const link = [...d.querySelectorAll<HTMLAnchorElement>('a[href]')].flatMap((a) => (/^(https?|mailto):/i.test(a.href) ? [...a.getClientRects()].map((q) => ({ url: a.href, x: q.left, y: q.top, w: q.width, h: q.height })) : []));
    const immagini = [...d.images].map((i) => i.getBoundingClientRect());
    const da = tagli(alto, utile, [...parole.map((p) => ({ su: p.y, giu: p.y + p.h })), ...immagini.map((q) => ({ su: q.top, giu: q.bottom }))]);

    const copia = d.documentElement.cloneNode(true) as HTMLElement;
    for (const x of copia.querySelectorAll('meta, title, link, script')) x.remove();
    const xml = new XMLSerializer().serializeToString(copia);
    const fogli: Foglio[] = [];
    for (let i = 0; i < da.length; i++) {
      const su = da[i]!;
      const giu = Math.min(da[i + 1] ?? alto, su + utile);
      const img = new Image();
      img.src = indirizzoSvg(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><foreignObject x="0" y="${bordo - su}" width="${w}" height="${alto + h}">${xml}</foreignObject></svg>`);
      await img.decode();
      const k = (LARGO / w) * NITIDO;
      tela.width = LARGO * NITIDO;
      tela.height = foglioAlto(LARGO) * NITIDO;
      penna.fillStyle = '#ffffff';
      penna.fillRect(0, 0, tela.width, tela.height);
      penna.save();
      penna.beginPath();
      penna.rect(0, Math.round(bordo * k), tela.width, Math.round((giu - su) * k));
      penna.clip();
      penna.drawImage(img, 0, 0, w * k, h * k);
      penna.restore();
      const b = await new Promise<Blob | null>((ok) => tela.toBlob(ok, 'image/jpeg', 0.92));
      if (!b) throw new Error('tela');
      const qui = <T extends Riquadro>(l: T[]) => l.filter((p) => p.y >= su - 1 && p.y < giu - 1).map((p) => ({ ...p, y: p.y - su + bordo }));
      fogli.push({ jpeg: new Uint8Array(await b.arrayBuffer()), larghi: tela.width, alti: tela.height, w, h, parole: qui(parole), link: qui(link) });
    }
    return fogli;
  } finally {
    f.remove();
  }
}

/** Some privacy settings make browsers give back a scrambled drawing. */
function telaSincera(tela: HTMLCanvasElement): boolean {
  tela.width = tela.height = 8;
  const p = tela.getContext('2d')!;
  p.fillStyle = '#123456';
  p.fillRect(0, 0, 8, 8);
  const l = p.getImageData(0, 0, 8, 8).data;
  return [...l].every((v, i) => Math.abs(v - [18, 52, 86, 255][i % 4]!) <= 3);
}

/** Every page of ours starts on a new sheet. Fails if this browser can't draw them. */
export async function creaPdf(pagine: string[], titolo: string): Promise<Blob> {
  const tela = document.createElement('canvas');
  if (!telaSincera(tela)) throw new Error('tela');
  const fogli: Foglio[] = [];
  for (const p of pagine) fogli.push(...(await disegna(p, tela)));
  return new Blob([scriviPdf(fogli, titolo)], { type: 'application/pdf' });
}
