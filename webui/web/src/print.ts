import type { Address, AttachmentView, MessageDetail } from '../../shared/types';
import { buildSrcdoc, escapeHtml } from '../../shared/srcdoc';
import { conferma } from './dialogs';
import { tr } from './language';
import { formatFullDate, formatSize } from './util';

export type Stampabile = Pick<MessageDetail, 'subject' | 'from' | 'to' | 'cc' | 'css' | 'htmlStyle' | 'text' | 'html'> & { date: string | null; attachments: AttachmentView[] };

/** Always on a white sheet, whatever the theme. */
const CARTA = { background: '#ffffff', text: '#1d1f23', muted: '#5c6370', link: '#1a5fd0', border: '#c9cdd4' };
const chi = (l: Address[]) => l.map((a) => (a.name ? `${a.name} <${a.address}>` : a.address)).join(', ');

/** The message as a page to print: who, when, what, then the same cleaned HTML shown on screen. */
export function paginaDaStampare(m: Stampabile): string {
  const riga = (nome: string, valore: string) => (valore ? `<div style="margin:2px 0"><b>${escapeHtml(nome)}</b> ${escapeHtml(valore)}</div>` : '');
  // `all: initial`: the message's own styles must not reach our heading.
  const testa = `<div style="all:initial;display:block;font:13px/1.5 system-ui,sans-serif;color:#1d1f23;padding-bottom:12px;margin-bottom:16px;border-bottom:1px solid #c9cdd4;overflow-wrap:anywhere">
<div style="font-size:20px;font-weight:700;margin-bottom:8px">${escapeHtml(m.subject || tr`(senza oggetto)`)}</div>
${riga(tr`Da:`, chi(m.from))}${riga(tr`A:`, chi(m.to))}${riga(tr`Cc:`, chi(m.cc))}${riga(tr`Data:`, m.date ? formatFullDate(m.date) : '')}${riga(tr`Allegati:`, m.attachments.map((a) => `${a.filename} (${formatSize(a.size)})`).join(', '))}</div>`;
  const corpo = m.html ?? `<div style="white-space:pre-wrap">${escapeHtml(m.text ?? '')}</div>`;
  return buildSrcdoc({ html: testa + corpo, css: m.html ? m.css : '', mode: 'light', designed: m.htmlStyle === 'designed', palette: CARTA });
}

/** The name browsers propose for the PDF. */
export const nomeStampa = (oggetto: string) => oggetto.replace(/[\p{Cc}\\/:*?"<>|]+/gu, ' ').replace(/\s+/g, ' ').trim().slice(0, 100) || 'Posta';

/**
 * Prints through a hidden frame. It can't run scripts (no `allow-scripts`), so sharing our origin gives the
 * message nothing: it only lets us call `print` on it.
 */
export function stampa(m: Stampabile): void {
  const f = document.createElement('iframe');
  f.setAttribute('sandbox', 'allow-same-origin allow-modals');
  f.setAttribute('aria-hidden', 'true');
  f.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden';
  f.onload = () => {
    const w = f.contentWindow;
    if (!w) return f.remove();
    const titolo = document.title;
    const nome = nomeStampa(m.subject);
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
  f.srcdoc = paginaDaStampare(m);
  document.body.appendChild(f);
}

/** Browsers make the PDF themselves, from the print window: here we say where. */
export async function esportaPdf(m: Stampabile): Promise<void> {
  if (await conferma(tr`Esportare la mail in PDF?`, tr`Continua`, { testo: tr`Si apre la finestra di stampa: come stampante o destinazione scegli “Salva come PDF”.` })) stampa(m);
}
