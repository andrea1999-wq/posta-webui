/**
 * A PDF of a message made here, without the print window. The browser draws the page (as the picture of an SVG that contains it),
 * every sheet becomes an image, and on top goes the text, invisible, so it can be searched and copied, with its links.
 * No scripts run and nothing is requested: the page already has its images inside.
 */
const MM = 72 / 25.4;
const A4 = { w: 210 * MM, h: 297 * MM };
const MARGINE = 15 * MM;
/** The width of the sheet inside its margins, in CSS pixels. */
const LARGO = 680;
const MAX_LARGO = 1200;
const NITIDO = 2;
const MAX_FOGLI = 150;
const MAX_PAROLE = 40_000;

export interface Parola { x: number; y: number; w: number; h: number; naturale: number; testo: string }
export interface Rimando { x: number; y: number; w: number; h: number; url: string }
export interface Foglio { jpeg: Uint8Array; w: number; h: number; da: number; a: number }

/** What Windows-1252 has between 0x80 and 0x9f. */
const EXTRA = '€\u0081‚ƒ„…†‡ˆ‰Š‹Œ\u008dŽ\u008f\u0090‘’“”•–—˜™š›œ\u009džŸ';
/** The text as a PDF string for the basic fonts; `null` if some character isn't in them. */
export function stringaPdf(s: string): string | null {
  let o = '';
  for (const c of s) {
    const n = c.codePointAt(0)!;
    const e = EXTRA.indexOf(c);
    const b = e >= 0 ? 0x80 + e : (n >= 0x20 && n < 0x7f) || (n >= 0xa0 && n <= 0xff) ? n : -1;
    if (b < 0) return null;
    o += b.toString(16).padStart(2, '0');
  }
  return `<${o}>`;
}
const utf16 = (s: string) => `<feff${Array.from({ length: s.length }, (_, i) => s.charCodeAt(i).toString(16).padStart(4, '0')).join('')}>`;
const num = (n: number) => String(Math.round(n * 100) / 100);

/** Puts the sheets together. `largo`: the width of the page in the same pixels as words and links. */
export function componi(titolo: string, largo: number, fogli: Foglio[], parole: Parola[], rimandi: Rimando[]): Uint8Array<ArrayBuffer> {
  const enc = new TextEncoder();
  const pezzi: Uint8Array[] = [];
  const posti: number[] = [];
  let lungo = 0;
  const metti = (x: string | Uint8Array) => {
    const b = typeof x === 'string' ? enc.encode(x) : x;
    pezzi.push(b);
    lungo += b.length;
  };
  const oggetto = (n: number, testa: string, dati?: Uint8Array) => {
    posti[n] = lungo;
    metti(`${n} 0 obj\n${testa}\n`);
    if (dati) {
      metti('stream\n');
      metti(dati);
      metti('\nendstream\n');
    }
    metti('endobj\n');
  };
  const k = (A4.w - 2 * MARGINE) / largo;
  const primo = 5;
  metti('%PDF-1.4\n');
  metti(new Uint8Array([0x25, 0xe2, 0xe3, 0xcf, 0xd3, 0x0a]));
  oggetto(1, '<</Type/Catalog/Pages 2 0 R/ViewerPreferences<</DisplayDocTitle true>>>>');
  oggetto(2, `<</Type/Pages/Count ${fogli.length}/Kids[${fogli.map((_, i) => `${primo + i * 3} 0 R`).join(' ')}]>>`);
  oggetto(3, '<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>');
  oggetto(4, `<</Title${utf16(titolo)}/Producer(Posta)>>`);
  fogli.forEach((f, i) => {
    const n = primo + i * 3;
    const alto = (f.a - f.da) * k;
    const cima = A4.h - MARGINE;
    const qui = (y: number, h: number) => y + h / 2 >= f.da && y + h / 2 < f.a;
    let c = `q ${num(largo * k)} 0 0 ${num(alto)} ${num(MARGINE)} ${num(cima - alto)} cm /I Do Q\nBT 3 Tr\n`;
    for (const p of parole) {
      if (!qui(p.y, p.h)) continue;
      const s = stringaPdf(p.testo);
      if (!s || !(p.naturale > 0) || !(p.w > 0)) continue;
      const corpo = p.h * 0.8 * k;
      // `naturale`: how wide the word would be with a one-pixel font.
      c += `/F ${num(corpo)} Tf ${num((100 * p.w * k) / (p.naturale * corpo))} Tz 1 0 0 1 ${num(MARGINE + p.x * k)} ${num(cima - (p.y + p.h * 0.8 - f.da) * k)} Tm ${s} Tj\n`;
    }
    const note = rimandi.filter((r) => qui(r.y, r.h) && /^(https?|mailto|tel):/i.test(r.url)).map((r) => {
      const alto1 = cima - (r.y - f.da) * k;
      const uri = encodeURI(r.url).replace(/%25/g, '%').replace(/[\\()]/g, '\\$&');
      return `<</Type/Annot/Subtype/Link/Border[0 0 0]/Rect[${num(MARGINE + r.x * k)} ${num(alto1 - r.h * k)} ${num(MARGINE + (r.x + r.w) * k)} ${num(alto1)}]/A<</S/URI/URI(${uri})>>>>`;
    });
    const testo = enc.encode(`${c}ET`);
    oggetto(n, `<</Type/Page/Parent 2 0 R/MediaBox[0 0 ${num(A4.w)} ${num(A4.h)}]/Resources<</XObject<</I ${n + 2} 0 R>>/Font<</F 3 0 R>>>>/Contents ${n + 1} 0 R${note.length ? `/Annots[${note.join('')}]` : ''}>>`);
    oggetto(n + 1, `<</Length ${testo.length}>>`, testo);
    oggetto(n + 2, `<</Type/XObject/Subtype/Image/Width ${f.w}/Height ${f.h}/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode/Length ${f.jpeg.length}>>`, f.jpeg);
  });
  const tabella = lungo;
  metti(`xref\n0 ${posti.length}\n0000000000 65535 f \n${posti.slice(1).map((p) => `${String(p).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<</Size ${posti.length}/Root 1 0 R/Info 4 0 R>>\nstartxref\n${tabella}\n%%EOF\n`);
  const out = new Uint8Array(lungo);
  let q = 0;
  for (const p of pezzi) {
    out.set(p, q);
    q += p.length;
  }
  return out;
}

/** The lowest row, in the last part of the sheet, that is all of one colour: cutting there splits neither a line nor a picture. */
export function taglio(px: Uint8ClampedArray, w: number, h: number): number {
  for (let r = h - 1; r > 0; r--) {
    const i = r * w * 4;
    let uguale = true;
    for (let x = 1; x < w && uguale; x++) for (let c = 0; c < 3; c++) if (Math.abs(px[i + x * 4 + c]! - px[i + c]!) > 6) uguale = false;
    if (uguale) return r;
  }
  return h;
}

function leggiPagina(doc: Document, misura: CanvasRenderingContext2D): { parole: Parola[]; rimandi: Rimando[] } {
  const parole: Parola[] = [];
  const w = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
  const r = doc.createRange();
  misura.font = '100px Helvetica, Arial, sans-serif';
  while (w.nextNode() && parole.length < MAX_PAROLE) {
    const n = w.currentNode as Text;
    const padre = n.parentElement;
    if (!padre || /^(STYLE|SCRIPT|TITLE)$/.test(padre.tagName)) continue;
    const s = doc.defaultView!.getComputedStyle(padre);
    if (s.visibility === 'hidden' || s.opacity === '0') continue;
    for (const m of n.data.matchAll(/\S+\s?/g)) {
      r.setStart(n, m.index);
      r.setEnd(n, m.index + m[0].trimEnd().length);
      const b = r.getBoundingClientRect();
      if (b.width < 1 || b.height < 4) continue;
      const testo = m[0].trimEnd();
      parole.push({ x: b.left, y: b.top, w: b.width, h: b.height, naturale: misura.measureText(testo).width / 100, testo });
    }
  }
  const rimandi = [...doc.querySelectorAll<HTMLAnchorElement>('a[href]')].flatMap((a) => [...a.getClientRects()].filter((b) => b.width > 1 && b.height > 1).map((b) => ({ x: b.left, y: b.top, w: b.width, h: b.height, url: a.getAttribute('href')! })));
  return { parole, rimandi };
}

/** The PDF of a complete page (see printDocument). Fails where the browser doesn't let a page be drawn, as Safari does. */
export async function creaPdf(documento: string, titolo: string): Promise<Blob> {
  const f = document.createElement('iframe');
  f.className = 'foglio-pdf';
  // Same origin only so it can be measured from here: scripts stay off.
  f.setAttribute('sandbox', 'allow-same-origin');
  f.setAttribute('aria-hidden', 'true');
  f.tabIndex = -1;
  f.style.width = `${LARGO}px`;
  try {
    await new Promise<void>((ok) => {
      f.onload = () => ok();
      f.srcdoc = documento;
      document.body.append(f);
    });
    const doc = f.contentDocument!;
    const radice = doc.documentElement;
    await Promise.all([...doc.images].filter((i) => i.getAttribute('src')).map((i) => i.decode().catch(() => undefined)));
    // A message wider than the sheet is made smaller, not cut.
    const largo = Math.min(MAX_LARGO, Math.max(LARGO, radice.scrollWidth));
    if (largo > LARGO) f.style.width = `${largo}px`;
    const alto = Math.ceil(Math.max(1, radice.getBoundingClientRect().height, doc.body.scrollHeight));
    const copia = radice.cloneNode(true) as HTMLElement;
    copia.querySelectorAll('meta, title').forEach((x) => x.remove());
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${largo}" height="${alto}"><foreignObject width="100%" height="100%">${new XMLSerializer().serializeToString(copia).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\ufffe\uffff]/g, '')}</foreignObject></svg>`;
    const figura = new Image();
    figura.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    await figura.decode();

    const tela = document.createElement('canvas');
    const ctx = tela.getContext('2d', { willReadFrequently: true })!;
    const { parole, rimandi } = leggiPagina(doc, ctx);
    const scala = (LARGO / largo) * NITIDO;
    const pagina = Math.floor((largo * (A4.h - 2 * MARGINE)) / (A4.w - 2 * MARGINE));
    const disegna = (da: number, a: number) => {
      tela.width = Math.round(largo * scala);
      tela.height = Math.max(1, Math.round((a - da) * scala));
      ctx.fillStyle = '#fff';
      ctx.fillRect(0, 0, tela.width, tela.height);
      ctx.setTransform(scala, 0, 0, scala, 0, -da * scala);
      ctx.drawImage(figura, 0, 0, largo, alto);
      ctx.setTransform(1, 0, 0, 1, 0, 0);
    };
    const fogli: Foglio[] = [];
    for (let da = 0; da < alto; ) {
      if (fogli.length >= MAX_FOGLI) throw new Error('troppo lungo');
      let a = Math.min(alto, da + pagina);
      disegna(da, a);
      if (a < alto) {
        const fascia = Math.floor(tela.height * 0.3);
        const t = taglio(ctx.getImageData(0, tela.height - fascia, tela.width, fascia).data, tela.width, fascia);
        if (t < fascia) {
          a = da + (tela.height - fascia + t) / scala;
          disegna(da, a);
        }
      }
      const b = await new Promise<Blob | null>((ok) => tela.toBlob(ok, 'image/jpeg', 0.92));
      if (!b) throw new Error('immagine');
      fogli.push({ jpeg: new Uint8Array(await b.arrayBuffer()), w: tela.width, h: tela.height, da, a });
      da = a;
    }
    return new Blob([componi(titolo, largo, fogli, parole, rimandi)], { type: 'application/pdf' });
  } finally {
    f.remove();
  }
}
