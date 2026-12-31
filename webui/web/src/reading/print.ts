import type { Address, AttachmentView, MessageDetail } from '../../../shared/types';
import { buildSrcdoc, escapeHtml } from '../../../shared/srcdoc';
import { confirm, pick } from '../core/dialogs';
import { saveWithLink } from './download';
import { tr } from '../core/language';
import { createPdf } from './pdf';
import { formatFullDate, formatSize } from '../core/util';

export type Printable = Pick<
  MessageDetail,
  'subject' | 'from' | 'to' | 'cc' | 'css' | 'htmlStyle' | 'text' | 'html'
> & { date: string | null; attachments: AttachmentView[] };

/** Always on a white sheet, whatever the theme. */
const PAPER = { background: '#ffffff', text: '#1d1f23', muted: '#5c6370', link: '#1a5fd0', border: '#c9cdd4' };
const who = (l: Address[]) => l.map((a) => (a.name ? `${a.name} <${a.address}>` : a.address)).join(', ');

/** The message as a page to print: who, when, what, then the same cleaned HTML shown on screen. */
export function pageToPrint(m: Printable): string {
  const row = (name: string, value: string) =>
    value ? `<div style="margin:2px 0"><b>${escapeHtml(name)}</b> ${escapeHtml(value)}</div>` : '';
  // `all: initial`: the message's own styles must not reach our heading.
  const head = `<div style="all:initial;display:block;background:#fff;font:13px/1.5 system-ui,sans-serif;color:#1d1f23;padding-bottom:12px;margin-bottom:16px;border-bottom:1px solid #c9cdd4;overflow-wrap:anywhere">
<div style="font-size:20px;font-weight:700;margin-bottom:8px">${escapeHtml(m.subject || tr`(senza oggetto)`)}</div>
${row(tr`Da:`, who(m.from))}${row(tr`A:`, who(m.to))}${row(tr`Cc:`, who(m.cc))}${row(tr`Data:`, m.date ? formatFullDate(m.date) : '')}${row(tr`Allegati:`, m.attachments.map((a) => `${a.filename} (${formatSize(a.size)})`).join(', '))}</div>`;
  const body = m.html ?? `<div style="white-space:pre-wrap">${escapeHtml(m.text ?? '')}</div>`;
  return buildSrcdoc({
    html: head + body,
    css: m.html ? m.css : '',
    mode: 'light',
    designed: m.htmlStyle === 'designed',
    palette: PAPER,
  });
}

/** The name browsers propose for the PDF. */
export const printName = (subject: string) =>
  subject
    .replace(/[\p{Cc}\\/:*?"<>|]+/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, 100) || 'Posta';

/** Several messages on one page: each in its own shadow tree, so their styles don't mix, and from a new sheet. */
function appendPages(d: Document, others: Printable[]) {
  for (const m of others) {
    const page = new DOMParser().parseFromString(pageToPrint(m), 'text/html');
    const home = d.createElement('div');
    home.style.cssText = 'all:initial;display:block;break-before:page';
    home.attachShadow({ mode: 'open' }).append(d.adoptNode(page.documentElement));
    d.documentElement.append(home);
  }
}

/**
 * Prints through a hidden frame. It can't run scripts (no `allow-scripts`), so sharing our origin gives the
 * message nothing: it only lets us call `print` on it.
 */
export function print(...l: Printable[]): void {
  const [m, ...others] = l;
  if (m) printPage(pageToPrint(m), m.subject, others);
}
/** The same for a page of ours that isn't a message. */
export function printPage(page: string, pageTitle: string, others: Printable[] = []): void {
  const f = document.createElement('iframe');
  f.setAttribute('sandbox', 'allow-same-origin allow-modals');
  f.setAttribute('aria-hidden', 'true');
  f.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden';
  f.onload = async () => {
    const w = f.contentWindow;
    if (!w) return f.remove();
    appendPages(w.document, others);
    if (others.length)
      await Promise.all(
        [...w.document.querySelectorAll('div')]
          .flatMap((x) => [...(x.shadowRoot?.querySelectorAll('img[src]') ?? [])])
          .map((x) => (x as HTMLImageElement).decode().catch(() => {})),
      );
    const title = document.title;
    const name = printName(pageTitle);
    w.document.title = name;
    document.title = name;
    const finish = () => {
      document.title = title;
      // Some browsers are still reading the page when they say it's over.
      setTimeout(() => f.remove(), 1000);
    };
    w.addEventListener('afterprint', finish, { once: true });
    w.focus();
    w.print();
  };
  f.srcdoc = page;
  document.body.appendChild(f);
}

/** Downloads the PDF. Where the browser can't draw it, its own print window makes one: there we say where. */
export async function exportPdf(...l: Printable[]): Promise<void> {
  if (!l.length) return;
  const name = printName(l[0]!.subject);
  let pdf: Blob;
  try {
    pdf = await createPdf(l.map(pageToPrint), name);
  } catch (e) {
    console.warn('PDF', e);
    if (
      await confirm(tr`Questo browser non riesce a creare il PDF da solo`, tr`Continua`, {
        text: tr`Si apre la finestra di stampa: come stampante o destinazione scegli “Salva come PDF”.`,
      })
    )
      print(...l);
    return;
  }
  saveWithLink(pdf, `${name}.pdf`);
}

/** With a conversation: only this message or all of them? Null: changed one's mind. */
export const askHowMuchMail = (title: string, howMany: number): Promise<'una' | 'tutta' | null> =>
  pick(title, [
    { value: 'una' as const, text: tr`Solo questa mail` },
    {
      value: 'tutta' as const,
      text: tr`Tutta la conversazione`,
      note: tr`${howMany} messaggi, dal più vecchio al più nuovo`,
    },
  ]);
