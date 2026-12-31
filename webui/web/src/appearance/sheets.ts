/**
 * On phones the dialogs that come up from the bottom go back down following the finger, and slide down also when they are
 * closed with their ×. One place for all of them: the components know nothing about it. Whole screens (the open mail, a
 * message being written) stay out of it.
 */
const NARROW_SCREEN = '(max-width: 860px)';
const CURVE = 'cubic-bezier(.3, 0, .15, 1)';
const LIFETIME = 240;
/** Pixels before a touch becomes a drag. */
export const THRESHOLD = 8;

/** Lifting the finger closes it: far enough, or quick enough (pixels per millisecond). */
export const closesDownward = (dy: number, height: number, velocity: number) =>
  dy > THRESHOLD && velocity > -0.2 && (dy > Math.min(height * 0.3, 260) || (velocity > 0.6 && dy > 24));
/** Null: not known yet. Only a movement downwards, more than sideways, takes the sheet. */
export const towardsBottom = (dx: number, dy: number): boolean | null =>
  Math.hypot(dx, dy) < THRESHOLD ? null : dy > Math.abs(dx) * 1.3;

const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
const SHEETS = '.overlay > .dialog';

/** From its top always; from the rest only if nothing under the finger can still scroll up. */
function grabbable(el: Element, sheet: Element): boolean {
  if (el.closest('.dialog-head')) return true;
  if (el.closest('input, textarea, select, [contenteditable], iframe')) return false;
  for (let x: Element | null = el; x && x !== sheet.parentElement; x = x.parentElement)
    if (x.scrollTop > 0) return false;
  return true;
}
/** Closes it the way its own component does, so that it can still ask first. */
const ask = (f: HTMLElement) => f.closest('.overlay')?.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));

function drag() {
  let sheet: HTMLElement | null = null;
  let taken = false;
  let x0 = 0;
  let y0 = 0;
  let y = 0;
  let when = 0;
  let velocity = 0;
  const slideBack = (f: HTMLElement) => {
    const from = f.style.transform;
    f.style.transform = '';
    if (from && !reducedMotion())
      f.animate([{ transform: from }, { transform: 'none' }], { duration: LIFETIME, easing: CURVE });
  };
  document.addEventListener(
    'touchstart',
    (e) => {
      if (taken && sheet) slideBack(sheet);
      taken = false;
      sheet = null;
      const el = e.target as Element;
      if (e.touches.length !== 1 || !matchMedia(NARROW_SCREEN).matches) return;
      const f = el.closest<HTMLElement>(SHEETS);
      if (!f || !grabbable(el, f)) return;
      sheet = f;
      x0 = e.touches[0]!.clientX;
      y0 = y = e.touches[0]!.clientY;
      when = e.timeStamp;
      velocity = 0;
    },
    { passive: true },
  );
  document.addEventListener(
    'touchmove',
    (e) => {
      if (!sheet) return;
      const t = e.touches[0]!;
      if (!taken) {
        const down = towardsBottom(t.clientX - x0, t.clientY - y0);
        if (down === null) return;
        if (!down || !e.cancelable) {
          sheet = null;
          return;
        }
        taken = true;
        y0 = t.clientY;
      }
      e.preventDefault();
      const time = Math.max(1, e.timeStamp - when);
      velocity = velocity * 0.4 + ((t.clientY - y) / time) * 0.6;
      y = t.clientY;
      when = e.timeStamp;
      sheet.style.transform = `translateY(${Math.max(0, y - y0)}px)`;
    },
    { passive: false },
  );
  const leave = (e: TouchEvent) => {
    const f = sheet;
    const was = taken;
    sheet = null;
    taken = false;
    if (!f || !was) return;
    // Held still before lifting: it isn't a flick.
    if (e.type === 'touchcancel' || !closesDownward(y - y0, f.offsetHeight, e.timeStamp - when > 80 ? 0 : velocity))
      return slideBack(f);
    ask(f);
    // Still there: it asked something, or it can't be closed.
    window.setTimeout(() => f.isConnected && !f.closest('[data-va]') && slideBack(f), 60);
  };
  document.addEventListener('touchend', leave);
  document.addEventListener('touchcancel', leave);
}

/** Closed in any way, a sheet goes down from where it was: React has already dropped it, so it is put back only to leave. */
function exits() {
  new MutationObserver((l) => {
    if (!matchMedia(NARROW_SCREEN).matches || reducedMotion()) return;
    for (const m of l)
      for (const n of m.removedNodes) {
        if (!(n instanceof HTMLElement) || n.isConnected) continue;
        const overlay = n.matches('.overlay') ? n : n.querySelector<HTMLElement>('.overlay');
        const f = overlay?.querySelector<HTMLElement>(':scope > .dialog');
        if (!overlay || !f) continue;
        overlay.inert = true;
        overlay.dataset.va = '';
        document.body.append(overlay);
        f.animate([{ transform: f.style.transform || 'none' }, { transform: 'translateY(100%)' }], {
          duration: LIFETIME,
          easing: CURVE,
          fill: 'forwards',
        });
        overlay.animate(
          [{ backgroundColor: getComputedStyle(overlay).backgroundColor }, { backgroundColor: 'transparent' }],
          { duration: LIFETIME, fill: 'forwards' },
        );
        window.setTimeout(() => overlay.remove(), LIFETIME);
      }
  }).observe(document.getElementById('root')!, { childList: true, subtree: true });
}

export function startSheets() {
  drag();
  exits();
}
