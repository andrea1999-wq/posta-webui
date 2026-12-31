import { useQuery } from '@tanstack/react-query';
import { Printer, ShieldCheck } from 'lucide-react';
import { escapeHtml } from '../../../../shared/srcdoc';
import type { InvoiceRow, InvoiceView as InvoicePage } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { printPage } from '../print';

/** The invoice on a white sheet, to print. */
export function invoiceToPrint(f: InvoicePage): string {
  const row = (r: InvoiceRow) =>
    `<tr><td style="padding:4px 12px 4px 0;vertical-align:top">${escapeHtml(r.label)}${r.note ? `<div style="color:#5c6370;font-size:12px">${escapeHtml(r.note)}</div>` : ''}</td><td style="padding:4px 0;text-align:end;vertical-align:top">${escapeHtml(r.value)}</td></tr>`;
  const sections = f.sections.map(
    (s) =>
      `<h2 style="font-size:14px;margin:18px 0 4px;border-bottom:1px solid #c9cdd4">${escapeHtml(s.title)}</h2><table style="width:100%;border-collapse:collapse">${s.rows.map(row).join('')}</table>`,
  );
  return `<!DOCTYPE html><html><head><meta charset="utf-8"><title>${escapeHtml(f.title)}</title></head><body style="font:13px/1.45 system-ui,sans-serif;color:#1d1f23;background:#fff;overflow-wrap:anywhere"><h1 style="font-size:20px;margin:0">${escapeHtml(f.title)}</h1><div>${escapeHtml([f.date, f.total].filter(Boolean).join(' · '))}</div>${sections.join('')}</body></html>`;
}

export function ReadInvoice({ f }: { f: InvoicePage }) {
  return (
    <article className="fattura">
      <header>
        <div className="grow">
          <h3>{f.title}</h3>
          <div className="muted">{[f.date, f.format].filter(Boolean).join(' · ')}</div>
          {f.signed && (
            <div className="muted firma">
              <ShieldCheck size={14} /> {tr`Firmata (firma non verificata)`}
            </div>
          )}
        </div>
        <strong className="totale">{f.total}</strong>
        <button
          className="icon-btn"
          onClick={() => printPage(invoiceToPrint(f), f.title)}
          title={tr`Stampa`}
          aria-label={tr`Stampa`}
        >
          <Printer size={17} />
        </button>
      </header>
      {f.sections.map((s, i) => (
        <section key={i} className={s.lines ? 'voci' : ''}>
          <h4>{s.title}</h4>
          <dl>
            {s.rows.map((r, n) => (
              <div key={n}>
                <dt>
                  {r.label}
                  {r.note && <small>{r.note}</small>}
                </dt>
                <dd>{r.value}</dd>
              </div>
            ))}
          </dl>
        </section>
      ))}
    </article>
  );
}

/** An electronic invoice as people read them: the server does the reading. */
export function AttachedInvoice({ url }: { url: string }) {
  const q = useQuery({
    queryKey: ['invoice', url],
    queryFn: () => api.invoice(url),
    staleTime: Infinity,
    retry: false,
  });
  if (q.error)
    return (
      <div className="dialog-body">
        <div className="error-text">{(q.error as Error).message}</div>
      </div>
    );
  if (!q.data)
    return (
      <div className="dialog-body" role="status">
        <div className="spinner" /> {tr`Carico…`}
      </div>
    );
  return (
    <div className="dialog-body">
      {q.data.invoices.map((f, i) => (
        <ReadInvoice key={i} f={f} />
      ))}
      <div className="hint">{q.data.warning}</div>
    </div>
  );
}
