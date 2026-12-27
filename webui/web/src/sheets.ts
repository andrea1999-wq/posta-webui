/**
 * On phones the dialogs that come up from the bottom go back down following the finger, and slide down also when they are
 * closed with their ×. One place for all of them: the components know nothing about it. Whole screens (the open mail, a
 * message being written) stay out of it.
 */
const STRETTO = '(max-width: 860px)';
const CURVA = 'cubic-bezier(.3, 0, .15, 1)';
const DURATA = 240;
/** Pixels before a touch becomes a drag. */
export const SOGLIA = 8;

/** Lifting the finger closes it: far enough, or quick enough (pixels per millisecond). */
export const chiudeGiu = (dy: number, alto: number, velocita: number) => dy > SOGLIA && velocita > -0.2 && (dy > Math.min(alto * 0.3, 260) || (velocita > 0.6 && dy > 24));
/** Null: not known yet. Only a movement downwards, more than sideways, takes the sheet. */
export const versoGiu = (dx: number, dy: number): boolean | null => (Math.hypot(dx, dy) < SOGLIA ? null : dy > Math.abs(dx) * 1.3);

const calmo = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
const FOGLI = '.overlay > .dialog';

/** From its top always; from the rest only if nothing under the finger can still scroll up. */
function prendibile(el: Element, foglio: Element): boolean {
  if (el.closest('.dialog-head')) return true;
  if (el.closest('input, textarea, select, [contenteditable], iframe')) return false;
  for (let x: Element | null = el; x && x !== foglio.parentElement; x = x.parentElement) if (x.scrollTop > 0) return false;
  return true;
}
/** Closes it the way its own component does, so that it can still ask first. */
const chiedi = (f: HTMLElement) => f.closest('.overlay')?.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));

function trascina() {
  let foglio: HTMLElement | null = null;
  let preso = false;
  let x0 = 0;
  let y0 = 0;
  let y = 0;
  let quando = 0;
  let velocita = 0;
  const torna = (f: HTMLElement) => {
    const da = f.style.transform;
    f.style.transform = '';
    if (da && !calmo()) f.animate([{ transform: da }, { transform: 'none' }], { duration: DURATA, easing: CURVA });
  };
  document.addEventListener(
    'touchstart',
    (e) => {
      if (preso && foglio) torna(foglio);
      preso = false;
      foglio = null;
      const el = e.target as Element;
      if (e.touches.length !== 1 || !matchMedia(STRETTO).matches) return;
      const f = el.closest<HTMLElement>(FOGLI);
      if (!f || !prendibile(el, f)) return;
      foglio = f;
      x0 = e.touches[0]!.clientX;
      y0 = y = e.touches[0]!.clientY;
      quando = e.timeStamp;
      velocita = 0;
    },
    { passive: true },
  );
  document.addEventListener(
    'touchmove',
    (e) => {
      if (!foglio) return;
      const t = e.touches[0]!;
      if (!preso) {
        const giu = versoGiu(t.clientX - x0, t.clientY - y0);
        if (giu === null) return;
        if (!giu || !e.cancelable) {
          foglio = null;
          return;
        }
        preso = true;
        y0 = t.clientY;
      }
      e.preventDefault();
      const tempo = Math.max(1, e.timeStamp - quando);
      velocita = velocita * 0.4 + ((t.clientY - y) / tempo) * 0.6;
      y = t.clientY;
      quando = e.timeStamp;
      foglio.style.transform = `translateY(${Math.max(0, y - y0)}px)`;
    },
    { passive: false },
  );
  const lascia = (e: TouchEvent) => {
    const f = foglio;
    const era = preso;
    foglio = null;
    preso = false;
    if (!f || !era) return;
    // Held still before lifting: it isn't a flick.
    if (e.type === 'touchcancel' || !chiudeGiu(y - y0, f.offsetHeight, e.timeStamp - quando > 80 ? 0 : velocita)) return torna(f);
    chiedi(f);
    // Still there: it asked something, or it can't be closed.
    window.setTimeout(() => f.isConnected && !f.closest('[data-va]') && torna(f), 60);
  };
  document.addEventListener('touchend', lascia);
  document.addEventListener('touchcancel', lascia);
}

/** Closed in any way, a sheet goes down from where it was: React has already dropped it, so it is put back only to leave. */
function uscite() {
  new MutationObserver((l) => {
    if (!matchMedia(STRETTO).matches || calmo()) return;
    for (const m of l)
      for (const n of m.removedNodes) {
        if (!(n instanceof HTMLElement) || n.isConnected) continue;
        const via = n.matches('.overlay') ? n : n.querySelector<HTMLElement>('.overlay');
        const f = via?.querySelector<HTMLElement>(':scope > .dialog');
        if (!via || !f) continue;
        via.inert = true;
        via.dataset.va = '';
        document.body.append(via);
        f.animate([{ transform: f.style.transform || 'none' }, { transform: 'translateY(100%)' }], { duration: DURATA, easing: CURVA, fill: 'forwards' });
        via.animate([{ backgroundColor: getComputedStyle(via).backgroundColor }, { backgroundColor: 'transparent' }], { duration: DURATA, fill: 'forwards' });
        window.setTimeout(() => via.remove(), DURATA);
      }
  }).observe(document.getElementById('root')!, { childList: true, subtree: true });
}

export function avviaFogli() {
  trascina();
  uscite();
}
