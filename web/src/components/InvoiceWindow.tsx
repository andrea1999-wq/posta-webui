import { X } from 'lucide-react';
import { type ReactNode, useEffect, useRef } from 'react';
import { createPortal } from 'react-dom';
import { tr } from '../language';

/** An invoice over the message. It closes with the X, a click outside, Esc, or Back. */
export function InvoiceWindow({ nome, onClose, children }: { nome: string; onClose: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const chiudi = useRef(onClose);
  chiudi.current = onClose;
  const esci = () => window.history.back();

  useEffect(() => {
    const prima = document.activeElement as HTMLElement | null;
    box.current?.querySelector<HTMLElement>('.dialog-head button')?.focus();
    // A PDF or another invoice opened from here closes first.
    const sotto = () => !!document.querySelector('dialog.pdf[open]') || [...document.querySelectorAll('.overlay.fattura')].at(-1) !== box.current;
    // Back closes the invoice, not the message underneath: the entry added here is the one it consumes.
    window.history.pushState(window.history.state, '', window.location.href);
    const indietro = (e: PopStateEvent) => {
      if (sotto()) return;
      e.stopImmediatePropagation();
      chiudi.current();
    };
    // Keys stay here: underneath are shortcuts that delete or archive.
    const tasti = (e: KeyboardEvent) => {
      if (sotto() || document.querySelector('.overlay.domanda')) return;
      e.stopImmediatePropagation();
      if (e.key !== 'Escape') return;
      e.preventDefault();
      esci();
    };
    window.addEventListener('popstate', indietro, true);
    window.addEventListener('keydown', tasti, true);
    return () => {
      window.removeEventListener('popstate', indietro, true);
      window.removeEventListener('keydown', tasti, true);
      prima?.focus?.();
    };
  }, []);

  return createPortal(
    <div ref={box} className="overlay fattura" onMouseDown={(e) => e.target === e.currentTarget && esci()}>
      <div className="dialog" role="dialog" aria-modal="true" aria-label={nome}>
        <div className="dialog-head">
          <h2 title={nome}>{nome}</h2>
          <button className="icon-btn" onClick={esci} title={tr`Chiudi`} aria-label={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        <div className="dialog-body">{children}</div>
      </div>
    </div>,
    document.body,
  );
}
