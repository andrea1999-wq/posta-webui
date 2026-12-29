import type { Address, AttachmentView, MessageDetail } from '../../../shared/types';
import { buildSrcdoc, escapeHtml } from '../../../shared/srcdoc';
import { conferma, scegli } from '../core/dialogs';
import { saveWithLink } from './download';
import { tr } from '../core/language';
import { creaPdf } from './pdf';
import { formatFullDate, formatSize } from '../core/util';

export type Stampabile = Pick<MessageDetail, 'subject' | 'from' | 'to' | 'cc' | 'css' | 'htmlStyle' | 'text' | 'html'> & { date: string | null; attachments: AttachmentView[] };

/** Always on a white sheet, whatever the theme. */
const CARTA = { background: '#ffffff', text: '#1d1f23', muted: '#5c6370', link: '#1a5fd0', border: '#c9cdd4' };
const chi = (l: Address[]) => l.map((a) => (a.name ? `${a.name} <${a.address}>` : a.address)).join(', ');

/** The message as a page to print: who, when, what, then the same cleaned HTML shown on screen. */
export function paginaDaStampare(m: Stampabile): string {
  const riga = (nome: string, valore: string) => (valore ? `<div style="margin:2px 0"><b>${escapeHtml(nome)}</b> ${escapeHtml(valore)}</div>` : '');
  // `all: initial`: the message's own styles must not reach our heading.
  const testa = `<div style="all:initial;display:block;background:#fff;font:13px/1.5 system-ui,sans-serif;color:#1d1f23;padding-bottom:12px;margin-bottom:16px;border-bottom:1px solid #c9cdd4;overflow-wrap:anywhere">
<div style="font-size:20px;font-weight:700;margin-bottom:8px">${escapeHtml(m.subject || tr`(senza oggetto)`)}</div>
${riga(tr`Da:`, chi(m.from))}${riga(tr`A:`, chi(m.to))}${riga(tr`Cc:`, chi(m.cc))}${riga(tr`Data:`, m.date ? formatFullDate(m.date) : '')}${riga(tr`Allegati:`, m.attachments.map((a) => `${a.filename} (${formatSize(a.size)})`).join(', '))}</div>`;
  const corpo = m.html ?? `<div style="white-space:pre-wrap">${escapeHtml(m.text ?? '')}</div>`;
  return buildSrcdoc({ html: testa + corpo, css: m.html ? m.css : '', mode: 'light', designed: m.htmlStyle === 'designed', palette: CARTA });
}

/** The name browsers propose for the PDF. */
export const nomeStampa = (oggetto: string) => oggetto.replace(/[\p{Cc}\\/:*?"<>|]+/gu, ' ').replace(/\s+/g, ' ').trim().slice(0, 100) || 'Posta';

/** Several messages on one page: each in its own shadow tree, so their styles don't mix, and from a new sheet. */
function affianca(d: Document, altri: Stampabile[]) {
  for (const m of altri) {
    const pagina = new DOMParser().parseFromString(paginaDaStampare(m), 'text/html');
    const casa = d.createElement('div');
    casa.style.cssText = 'all:initial;display:block;break-before:page';
    casa.attachShadow({ mode: 'open' }).append(d.adoptNode(pagina.documentElement));
    d.documentElement.append(casa);
  }
}

/**
 * Prints through a hidden frame. It can't run scripts (no `allow-scripts`), so sharing our origin gives the
 * message nothing: it only lets us call `print` on it.
 */
export function stampa(...l: Stampabile[]): void {
  const [m, ...altri] = l;
  if (m) stampaPagina(paginaDaStampare(m), m.subject, altri);
}
/** The same for a page of ours that isn't a message. */
export function stampaPagina(pagina: string, titoloPagina: string, altri: Stampabile[] = []): void {
  const f = document.createElement('iframe');
  f.setAttribute('sandbox', 'allow-same-origin allow-modals');
  f.setAttribute('aria-hidden', 'true');
  f.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden';
  f.onload = async () => {
    const w = f.contentWindow;
    if (!w) return f.remove();
    affianca(w.document, altri);
    if (altri.length) await Promise.all([...w.document.querySelectorAll('div')].flatMap((x) => [...(x.shadowRoot?.querySelectorAll('img[src]') ?? [])]).map((x) => (x as HTMLImageElement).decode().catch(() => {})));
    const titolo = document.title;
    const nome = nomeStampa(titoloPagina);
    w.document.title = nome;
    document.title = nome;
    const fine = () => {
      document.title = titolo;
      // Some browsers are still reading the page when they say it's over.
      setTimeout(() => f.remove(), 1000);
    };
    w.addEventListener('afterprint', fine, { once: true });
    w.focus();
    w.print();
  };
  f.srcdoc = pagina;
  document.body.appendChild(f);
}

/** Downloads the PDF. Where the browser can't draw it, its own print window makes one: there we say where. */
export async function esportaPdf(...l: Stampabile[]): Promise<void> {
  if (!l.length) return;
  const nome = nomeStampa(l[0]!.subject);
  let pdf: Blob;
  try {
    pdf = await creaPdf(l.map(paginaDaStampare), nome);
  } catch (e) {
    console.warn('PDF', e);
    if (await conferma(tr`Questo browser non riesce a creare il PDF da solo`, tr`Continua`, { testo: tr`Si apre la finestra di stampa: come stampante o destinazione scegli “Salva come PDF”.` })) stampa(...l);
    return;
  }
  saveWithLink(pdf, `${nome}.pdf`);
}

/** With a conversation: only this message or all of them? Null: changed one's mind. */
export const quantaPosta = (titolo: string, quanti: number): Promise<'una' | 'tutta' | null> =>
  scegli(titolo, [
    { valore: 'una' as const, testo: tr`Solo questa mail` },
    { valore: 'tutta' as const, testo: tr`Tutta la conversazione`, nota: tr`${quanti} messaggi, dal più vecchio al più nuovo` },
  ]);
