import { useEffect, type PointerEvent as ReactPointerEvent } from 'react';

/** How far the mouse goes before it's a drag, and how long a finger rests (a finger that moves at once is scrolling). */
const STEP = 5;
const FINGER_WAIT = 350;

let inProgress = false;
const stopped = (m: TouchEvent) => {
  if (inProgress && m.cancelable) m.preventDefault();
};
/**
 * Keeps the page from scrolling under a finger that is dragging. It has to be listening before the
 * finger comes down, or the browser doesn't ask: that's why it's here and not where the drag starts.
 */
export function useStillPage(): void {
  useEffect(() => {
    window.addEventListener('touchmove', stopped, { passive: false });
    return () => window.removeEventListener('touchmove', stopped);
  }, []);
}

export interface Dragging {
  /** `x`, `y`: how far from where it started, and where it is now, in screen pixels. */
  onDrag: (dx: number, dy: number, x: number, y: number) => void;
  /** `yes`: let go normally; otherwise it was cancelled (Esc, a call coming in…). */
  end: (yes: boolean) => void;
}

/** Follows the pointer until it's let go. What was grabbed may be redrawn elsewhere meanwhile: the window listens. */
export function drag(e: ReactPointerEvent, t: Dragging): void {
  if (e.button !== 0 || !e.isPrimary) return;
  const [x0, y0, id, finger] = [e.clientX, e.clientY, e.pointerId, e.pointerType !== 'mouse'];
  let departed = false;
  // The finger stays tied to what it touched first, even once that is redrawn elsewhere and out of the page.
  const taken = e.currentTarget as HTMLElement;
  taken.addEventListener('touchmove', stopped, { passive: false });
  const parts = () => {
    departed = inProgress = true;
    document.body.classList.add('trascina');
    if (finger) navigator.vibrate?.(15);
  };
  const wait = finger ? window.setTimeout(parts, FINGER_WAIT) : 0;
  let [xu, yu] = [x0, y0];
  const moves = (m: PointerEvent) => {
    if (m.pointerId !== id) return;
    [xu, yu] = [m.clientX, m.clientY];
    const [dx, dy] = [m.clientX - x0, m.clientY - y0];
    if (!departed) {
      if (Math.hypot(dx, dy) < (finger ? 10 : STEP)) return;
      if (finger) return close(false);
      parts();
    }
    t.onDrag(dx, dy, m.clientX, m.clientY);
  };
  const menu = (m: Event) => finger && m.preventDefault();
  const leave = (m: PointerEvent) => m.pointerId === id && close(m.type === 'pointerup');
  const esc = (k: KeyboardEvent) => {
    if (k.key !== 'Escape' || !departed) return;
    k.stopPropagation();
    close(false);
  };
  /** After a drag the browser still sends a click: it must not open the event. Only that one: whoever is quick may already be pressing something else. */
  const click = (m: MouseEvent) => {
    if (Math.hypot(m.clientX - xu, m.clientY - yu) > 3) return;
    m.stopPropagation();
    m.preventDefault();
  };
  function close(yes: boolean) {
    window.clearTimeout(wait);
    taken.removeEventListener('touchmove', stopped);
    window.removeEventListener('pointermove', moves);
    window.removeEventListener('pointerup', leave);
    window.removeEventListener('pointercancel', leave);
    window.removeEventListener('contextmenu', menu, true);
    window.removeEventListener('keydown', esc, true);
    document.body.classList.remove('trascina');
    inProgress = false;
    if (!departed) return;
    window.addEventListener('click', click, true);
    window.setTimeout(() => window.removeEventListener('click', click, true), 50);
    t.end(yes);
  }
  window.addEventListener('pointermove', moves);
  window.addEventListener('pointerup', leave);
  window.addEventListener('pointercancel', leave);
  window.addEventListener('contextmenu', menu, true);
  window.addEventListener('keydown', esc, true);
}

/** The day under the pointer: the boxes say theirs in `data-giorno`. */
export const dayUnder = (x: number, y: number): string | undefined =>
  document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-giorno]')?.dataset.giorno;
