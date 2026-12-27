import { buildSrcdoc, escapeHtml } from '../../shared/srcdoc';
import type { Address, EmlDetail, MessageDetail } from '../../shared/types';
import { conferma } from './dialogs';
import { saveWithLink } from './download';
import { tr } from './language';
import { creaPdf } from './pdf';
import { formatFullDate, formatSize } from './util';

type Printable = Pick<MessageDetail | EmlDetail, 'subject' | 'from' | 'to' | 'cc' | 'date' | 'text' | 'html' | 'css' | 'htmlStyle' | 'attachments'>;

const CARTA = { background: '#ffffff', text: '#1d1f23', muted: '#5f636b', link: '#1a5fd0', border: '#c9ccd2' };
const persone = (l: Address[]) => l.map((a) => (a.name ? `${a.name} <${a.address}>` : a.address)).join(', ');

/** The name of the PDF: date and subject, without what a file name can't hold. */
export function printTitle(d: Pick<Printable, 'subject' | 'date'>): string {
  const oggetto = (d.subject || tr`(senza oggetto)`).replace(/[\p{Cc}/\\:*?"<>|]+/gu, ' ').replace(/\s+/g, ' ').trim().slice(0, 120);
  return `${d.date ? `${d.date.slice(0, 10)} ` : ''}${oggetto}`;
}

/**
 * The message as a sheet to print, always on white: who, to whom, when, the attachments and then the body, or its plain text
 * if that is what is being read. `busta`: the sender and date of the certified mail envelope it came in.
 */
export function printDocument(d: Printable, soloTesto = false, busta?: string): string {
  // The styles of the message come after ours: "all: initial" on every piece keeps them out.
  const pezzo = (tag: string, stile: string, dentro: string) => `<${tag} style="all:initial;${stile}">${dentro}</${tag}>`;
  const riga = (nome: string, valore: string) => (valore ? pezzo('div', 'display:block;font:13px/1.5 system-ui,sans-serif;color:#1d1f23;overflow-wrap:anywhere', `<b>${escapeHtml(nome)}:</b> ${escapeHtml(valore)}`) : '');
  const testata = pezzo('div', 'display:block;border-bottom:1px solid #c9ccd2;padding-bottom:12px;margin-bottom:16px',
    pezzo('div', 'display:block;font:700 20px/1.3 system-ui,sans-serif;color:#1d1f23;margin-bottom:8px;overflow-wrap:anywhere', escapeHtml(d.subject || tr`(senza oggetto)`)) +
    riga(tr`Da`, persone(d.from)) + riga(tr`A`, persone(d.to)) + riga('Cc', persone(d.cc)) + riga(tr`Data`, d.date ? formatFullDate(d.date) : '') + riga(tr`Busta PEC`, busta ?? '') +
    riga(tr`Allegati`, d.attachments.filter((a) => !a.inline).map((a) => `${a.filename} (${formatSize(a.size)})`).join(', ')));
  const html = d.html !== null && !soloTesto ? d.html : `<div style="white-space:pre-wrap">${escapeHtml(d.text ?? '')}</div>`;
  return buildSrcdoc({ html, css: soloTesto ? '' : d.css, mode: 'paper', palette: CARTA, stampa: { titolo: printTitle(d), testata } });
}

let foglio: HTMLIFrameElement | null = null;

/** Opens the print window for that sheet alone. The frame is of our origin only so that print() can be called on it: scripts stay off. */
export function print(documento: string, titolo: string): void {
  foglio?.remove();
  const f = (foglio = document.createElement('iframe'));
  f.className = 'foglio-stampa';
  f.setAttribute('sandbox', 'allow-same-origin allow-modals');
  f.setAttribute('aria-hidden', 'true');
  f.tabIndex = -1;
  f.srcdoc = documento;
  f.onload = () => {
    // Some browsers name the file after the page, not after the frame.
    const prima = document.title;
    document.title = titolo;
    f.contentWindow?.focus();
    f.contentWindow?.print();
    setTimeout(() => {
      if (document.title === titolo) document.title = prima;
    }, 1000);
  };
  document.body.append(f);
}

/** The PDF, straight among the downloads. Where the browser doesn't let us make it (Safari) there is still the print window. */
export async function exportPdf(documento: string, titolo: string): Promise<void> {
  let pdf: Blob;
  try {
    pdf = await creaPdf(documento, titolo);
  } catch (e) {
    console.info('PDF', e);
    if (await conferma(tr`Esporta in PDF`, tr`Continua`, { testo: tr`Questo browser non mi lascia creare il PDF da solo. Si apre la finestra di stampa: come stampante scegli “Salva come PDF”.` })) print(documento, titolo);
    return;
  }
  saveWithLink(pdf, `${titolo}.pdf`);
}
