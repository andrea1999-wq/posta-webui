/**
 * Makes a PDF from pages of our own (see print.ts), without the browser's print window. The browser itself draws
 * each sheet; an invisible layer of text on top lets one search, select and follow links.
 */

export interface Pane {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface Word extends Pane {
  text: string;
  /** Width in Helvetica at 1px, to stretch it to the real one. */ base: number;
}
export interface Sheet {
  jpeg: Uint8Array;
  wideOnes: number;
  heights: number;
  /** Page units per point. */ w: number;
  h: number;
  words: Word[];
  link: (Pane & { url: string })[];
}

const A4 = { w: 595.28, h: 841.89 };
/** Sheet width in CSS pixels, and white space above and below the text. */
const WIDE = 794;
const EDGE = 38;
const SHARPNESS = 2;

/** Where to cut a tall page: never through a line or a small picture, unless there's nothing else to do. */
export function pageCuts(height: number, sheet: number, filled: { top: number; bottom: number }[]): number[] {
  const l = [0];
  const sorted = filled.filter((p) => p.bottom - p.top < sheet * 0.6).sort((a, b) => b.top - a.top);
  for (let from = 0; from + sheet < height;) {
    let a = from + sheet;
    for (const p of sorted) if (p.top < a && p.bottom > a) a = p.top;
    if (a < from + sheet * 0.3) a = from + sheet;
    l.push(a);
    from = a;
  }
  return l;
}

const WIN = '€\u0081‚ƒ„…†‡ˆ‰Š‹Œ\u008dŽ\u008f\u0090‘’“”•–—˜™š›œ\u009džŸ';
/** A PDF string in the encoding of its built-in fonts; null if nothing of it can be written. */
export function pdfString(s: string): string | null {
  let done = 0;
  let o = '';
  for (const c of s) {
    const n = c.codePointAt(0)!;
    const i = WIN.indexOf(c);
    const b = (n >= 32 && n < 127) || (n >= 160 && n < 256) ? n : i >= 0 ? 128 + i : 63;
    if (b !== 63 || c === '?') done++;
    o +=
      b === 40 || b === 41 || b === 92
        ? `\\${String.fromCharCode(b)}`
        : b < 127
          ? String.fromCharCode(b)
          : `\\${b.toString(8)}`;
  }
  return done ? `(${o})` : null;
}
/** Text for the document's properties: any language. */
const unicode = (s: string) =>
  `<FEFF${[...Array(s.length).keys()].map((i) => s.charCodeAt(i).toString(16).padStart(4, '0')).join('')}>`;
const n = (x: number) => String(Math.round(x * 100) / 100);

export function writePdf(sheets: Sheet[], title: string): Uint8Array<ArrayBuffer> {
  const pieces: Uint8Array[] = [];
  const where: number[] = [];
  let long = 0;
  const enc = new TextEncoder();
  const put = (x: string | Uint8Array) => {
    const b = typeof x === 'string' ? enc.encode(x) : x;
    pieces.push(b);
    long += b.length;
  };
  const subject = (id: number, text: string, stream?: Uint8Array) => {
    where[id] = long;
    put(`${id} 0 obj\n${text}\n`);
    if (stream) {
      put('stream\n');
      put(stream);
      put('\nendstream\n');
    }
    put('endobj\n');
  };
  put('%PDF-1.4\n');
  put(new Uint8Array([37, 226, 227, 207, 211, 10]));
  subject(1, '<< /Type /Catalog /Pages 2 0 R >>');
  subject(
    2,
    `<< /Type /Pages /Count ${sheets.length} /Kids [${sheets.map((_, i) => `${5 + i * 3} 0 R`).join(' ')}] >>`,
  );
  subject(3, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
  subject(4, `<< /Title ${unicode(title)} /Producer (Posta) >>`);
  sheets.forEach((f, i) => {
    const id = 5 + i * 3;
    const k = A4.w / f.w;
    const y = (v: number) => A4.h - v * k;
    const text = f.words.flatMap((p) => {
      const s = pdfString(p.text);
      // The baseline is about a fifth up from the bottom of the line.
      return s && p.w > 0 && p.base > 0
        ? [
            `${n((p.w / (p.base * p.h * 0.8)) * 100)} Tz /F1 ${n(p.h * 0.8 * k)} Tf 1 0 0 1 ${n(p.x * k)} ${n(y(p.y + p.h * 0.78))} Tm ${s} Tj`,
          ]
        : [];
    });
    const link = f.link.map(
      (l) =>
        `<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [${n(l.x * k)} ${n(y(l.y + l.h))} ${n((l.x + l.w) * k)} ${n(y(l.y))}] /A << /S /URI /URI ${pdfString(l.url)} >> >>`,
    );
    subject(
      id,
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${A4.w} ${A4.h}] /Resources << /Font << /F1 3 0 R >> /XObject << /I ${id + 2} 0 R >> >> /Contents ${id + 1} 0 R${link.length ? ` /Annots [${link.join(' ')}]` : ''} >>`,
    );
    const c = enc.encode(`q ${A4.w} 0 0 ${A4.h} 0 0 cm /I Do Q\nBT 3 Tr\n${text.join('\n')}\nET`);
    subject(id + 1, `<< /Length ${c.length} >>`, c);
    subject(
      id + 2,
      `<< /Type /XObject /Subtype /Image /Width ${f.wideOnes} /Height ${f.heights} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${f.jpeg.length} >>`,
      f.jpeg,
    );
  });
  const start = long;
  put(
    `xref\n0 ${where.length}\n0000000000 65535 f \n${where
      .slice(1)
      .map((d) => `${String(d).padStart(10, '0')} 00000 n \n`)
      .join('')}trailer\n<< /Size ${where.length} /Root 1 0 R /Info 4 0 R >>\nstartxref\n${start}\n%%EOF\n`,
  );
  const everything = new Uint8Array(long);
  let p = 0;
  for (const b of pieces) {
    everything.set(b, p);
    p += b.length;
  }
  return everything;
}

/** Line breaks and tabs would be dropped from the address, and with them those of plain-text messages. */
const svgAddress = (s: string) =>
  `data:image/svg+xml;charset=utf-8,${s.replace(/[%#\n\r\t]/g, (c) => encodeURIComponent(c))}`;

function open(html: string): Promise<HTMLIFrameElement> {
  return new Promise((ok) => {
    const f = document.createElement('iframe');
    // No scripts, as everywhere: our origin only lets us measure it.
    f.setAttribute('sandbox', 'allow-same-origin');
    f.setAttribute('aria-hidden', 'true');
    f.setAttribute('scrolling', 'no');
    f.style.cssText = `position:fixed;left:-20000px;top:0;width:${WIDE}px;height:${tallSheet(WIDE)}px;border:0;visibility:hidden`;
    f.onload = () => ok(f);
    f.srcdoc = html;
    document.body.appendChild(f);
  });
}
const tallSheet = (width: number) => Math.round((width * A4.h) / A4.w);

async function draw(html: string, canvas: HTMLCanvasElement): Promise<Sheet[]> {
  const f = await open(html);
  try {
    const d = f.contentDocument!;
    // Messages wider than the sheet get smaller, instead of being cut.
    const w = Math.min(2000, Math.max(WIDE, d.documentElement.scrollWidth, d.body.scrollWidth));
    const h = tallSheet(w);
    f.style.width = `${w}px`;
    f.style.height = `${h}px`;
    const margin = Math.round((EDGE * w) / WIDE);
    const usable = h - margin * 2;
    await new Promise((ok) => setTimeout(ok, 0));
    const height = Math.max(1, Math.ceil(d.body.getBoundingClientRect().bottom), d.body.scrollHeight);

    const pencil = canvas.getContext('2d', { willReadFrequently: false })!;
    pencil.font = '100px Helvetica, Arial, sans-serif';
    const words: Word[] = [];
    const walker = d.createTreeWalker(d.body, NodeFilter.SHOW_TEXT);
    const r = d.createRange();
    for (let t = walker.nextNode(); t; t = walker.nextNode()) {
      const p = t.parentElement;
      if (!p || /^(style|script|title)$/i.test(p.tagName) || !t.nodeValue!.trim()) continue;
      for (const m of t.nodeValue!.matchAll(/\S+/g)) {
        r.setStart(t, m.index);
        r.setEnd(t, m.index + m[0].length);
        const q = r.getClientRects()[0];
        if (q && q.width > 0 && q.height > 1)
          words.push({
            text: m[0],
            x: q.left,
            y: q.top,
            w: q.width,
            h: q.height,
            base: pencil.measureText(m[0]).width / 100,
          });
      }
    }
    const link = [...d.querySelectorAll<HTMLAnchorElement>('a[href]')].flatMap((a) =>
      /^(https?|mailto):/i.test(a.href)
        ? [...a.getClientRects()].map((q) => ({ url: a.href, x: q.left, y: q.top, w: q.width, h: q.height }))
        : [],
    );
    const images = [...d.images].map((i) => i.getBoundingClientRect());
    const from = pageCuts(height, usable, [
      ...words.map((p) => ({ top: p.y, bottom: p.y + p.h })),
      ...images.map((q) => ({ top: q.top, bottom: q.bottom })),
    ]);

    const copy = d.documentElement.cloneNode(true) as HTMLElement;
    for (const x of copy.querySelectorAll('meta, title, link, script')) x.remove();
    const xml = new XMLSerializer().serializeToString(copy);
    const sheets: Sheet[] = [];
    for (let i = 0; i < from.length; i++) {
      const top = from[i]!;
      const bottom = Math.min(from[i + 1] ?? height, top + usable);
      const img = new Image();
      img.src = svgAddress(
        `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><foreignObject x="0" y="${margin - top}" width="${w}" height="${height + h}">${xml}</foreignObject></svg>`,
      );
      await img.decode();
      const k = (WIDE / w) * SHARPNESS;
      canvas.width = WIDE * SHARPNESS;
      canvas.height = tallSheet(WIDE) * SHARPNESS;
      pencil.fillStyle = '#ffffff';
      pencil.fillRect(0, 0, canvas.width, canvas.height);
      pencil.save();
      pencil.beginPath();
      pencil.rect(0, Math.round(margin * k), canvas.width, Math.round((bottom - top) * k));
      pencil.clip();
      pencil.drawImage(img, 0, 0, w * k, h * k);
      pencil.restore();
      const b = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, 'image/jpeg', 0.92));
      if (!b) throw new Error('tela');
      const here = <T extends Pane>(l: T[]) =>
        l.filter((p) => p.y >= top - 1 && p.y < bottom - 1).map((p) => ({ ...p, y: p.y - top + margin }));
      sheets.push({
        jpeg: new Uint8Array(await b.arrayBuffer()),
        wideOnes: canvas.width,
        heights: canvas.height,
        w,
        h,
        words: here(words),
        link: here(link),
      });
    }
    return sheets;
  } finally {
    f.remove();
  }
}

/** Some privacy settings make browsers give back a scrambled drawing. */
function honestCanvas(canvas: HTMLCanvasElement): boolean {
  canvas.width = canvas.height = 8;
  const p = canvas.getContext('2d')!;
  p.fillStyle = '#123456';
  p.fillRect(0, 0, 8, 8);
  const l = p.getImageData(0, 0, 8, 8).data;
  return [...l].every((v, i) => Math.abs(v - [18, 52, 86, 255][i % 4]!) <= 3);
}

/** Every page of ours starts on a new sheet. Fails if this browser can't draw them. */
export async function createPdf(pages: string[], title: string): Promise<Blob> {
  const canvas = document.createElement('canvas');
  if (!honestCanvas(canvas)) throw new Error('tela');
  const sheets: Sheet[] = [];
  for (const p of pages) sheets.push(...(await draw(p, canvas)));
  return new Blob([writePdf(sheets, title)], { type: 'application/pdf' });
}
