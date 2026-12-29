import { useEffect, type PointerEvent as ReactPointerEvent } from 'react';

/** How far the mouse goes before it's a drag, and how long a finger rests (a finger that moves at once is scrolling). */
const PASSO = 5;
const ATTESA_DITO = 350;

let inCorso = false;
const fermo = (m: TouchEvent) => {
  if (inCorso && m.cancelable) m.preventDefault();
};
/**
 * Keeps the page from scrolling under a finger that is dragging. It has to be listening before the
 * finger comes down, or the browser doesn't ask: that's why it's here and not in `trascina`.
 */
export function usePaginaFerma(): void {
  useEffect(() => {
    window.addEventListener('touchmove', fermo, { passive: false });
    return () => window.removeEventListener('touchmove', fermo);
  }, []);
}

export interface Trascina {
  /** `x`, `y`: how far from where it started, and where it is now, in screen pixels. */
  muovi: (dx: number, dy: number, x: number, y: number) => void;
  /** `si`: let go normally; otherwise it was cancelled (Esc, a call coming in…). */
  fine: (si: boolean) => void;
}

/** Follows the pointer until it's let go. What was grabbed may be redrawn elsewhere meanwhile: the window listens. */
export function trascina(e: ReactPointerEvent, t: Trascina): void {
  if (e.button !== 0 || !e.isPrimary) return;
  const [x0, y0, id, dito] = [e.clientX, e.clientY, e.pointerId, e.pointerType !== 'mouse'];
  let partito = false;
  // The finger stays tied to what it touched first, even once that is redrawn elsewhere and out of the page.
  const preso = e.currentTarget as HTMLElement;
  preso.addEventListener('touchmove', fermo, { passive: false });
  const parti = () => {
    partito = inCorso = true;
    document.body.classList.add('trascina');
    if (dito) navigator.vibrate?.(15);
  };
  const attesa = dito ? window.setTimeout(parti, ATTESA_DITO) : 0;
  let [xu, yu] = [x0, y0];
  const muove = (m: PointerEvent) => {
    if (m.pointerId !== id) return;
    [xu, yu] = [m.clientX, m.clientY];
    const [dx, dy] = [m.clientX - x0, m.clientY - y0];
    if (!partito) {
      if (Math.hypot(dx, dy) < (dito ? 10 : PASSO)) return;
      if (dito) return chiudi(false);
      parti();
    }
    t.muovi(dx, dy, m.clientX, m.clientY);
  };
  const menu = (m: Event) => dito && m.preventDefault();
  const lascia = (m: PointerEvent) => m.pointerId === id && chiudi(m.type === 'pointerup');
  const esc = (k: KeyboardEvent) => {
    if (k.key !== 'Escape' || !partito) return;
    k.stopPropagation();
    chiudi(false);
  };
  /** After a drag the browser still sends a click: it must not open the event. Only that one: whoever is quick may already be pressing something else. */
  const clic = (m: MouseEvent) => {
    if (Math.hypot(m.clientX - xu, m.clientY - yu) > 3) return;
    m.stopPropagation();
    m.preventDefault();
  };
  function chiudi(si: boolean) {
    window.clearTimeout(attesa);
    preso.removeEventListener('touchmove', fermo);
    window.removeEventListener('pointermove', muove);
    window.removeEventListener('pointerup', lascia);
    window.removeEventListener('pointercancel', lascia);
    window.removeEventListener('contextmenu', menu, true);
    window.removeEventListener('keydown', esc, true);
    document.body.classList.remove('trascina');
    inCorso = false;
    if (!partito) return;
    window.addEventListener('click', clic, true);
    window.setTimeout(() => window.removeEventListener('click', clic, true), 50);
    t.fine(si);
  }
  window.addEventListener('pointermove', muove);
  window.addEventListener('pointerup', lascia);
  window.addEventListener('pointercancel', lascia);
  window.addEventListener('contextmenu', menu, true);
  window.addEventListener('keydown', esc, true);
}

/** The day under the pointer: the boxes say theirs in `data-giorno`. */
export const giornoSotto = (x: number, y: number): string | undefined => document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-giorno]')?.dataset.giorno;
