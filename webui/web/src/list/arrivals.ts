import { useLayoutEffect, useRef, type RefObject } from 'react';

/** How long the list takes to make room for new mail. */
export const LIFETIME = 260;
/** More than this at once is another list, not mail arriving. */
const MAXIMUMS = 12;

/** The rows that have just arrived: above one that was already there. Older ones, added at the end while scrolling, don't count. */
export function arrived(before: readonly string[], after: readonly string[]): string[] {
  const known = new Set(before);
  const latest = after.findLastIndex((k) => known.has(k));
  const newKeys = after.slice(0, Math.max(0, latest)).filter((k) => !known.has(k));
  return newKeys.length > MAXIMUMS ? [] : newKeys;
}

/** The rows that have just gone, deleted or moved elsewhere. */
export function vanished(before: readonly string[], after: readonly string[]): string[] {
  const still = new Set(after);
  const gone = before.filter((k) => !still.has(k));
  return gone.length > MAXIMUMS ? [] : gone;
}

/** New mail fades in and what is deleted fades out, while the rows below slide to their new place. `view`: which list it is; when it changes nothing moves. */
export function useArrivals(ref: RefObject<HTMLElement | null>, view: string, keys: string[]) {
  const before = useRef<{
    view: string;
    keys: string[];
    rows: Map<string, { el: HTMLElement; top: number; left: number; width: number }>;
  }>({ view: '', keys: [], rows: new Map() });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const rows = new Map(
      [...el.querySelectorAll<HTMLElement>('[data-riga]')].map((r) => [
        r.dataset.riga!,
        { el: r, top: r.offsetTop, left: r.offsetLeft, width: r.offsetWidth },
      ]),
    );
    const p = before.current;
    before.current = { view, keys, rows };
    if (p.view !== view || !p.keys.length || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const scrolled = el.scrollTop;
    const bottom = scrolled + el.clientHeight;
    // Whoever has scrolled down sees nothing arrive: the browser holds the place.
    const newKeys = scrolled > 200 ? [] : arrived(p.keys, keys);
    const gone = vanished(p.keys, keys)
      .flatMap((k) => p.rows.get(k) ?? [])
      .filter((r) => r.top < bottom && !r.el.isConnected);
    // A row swiped away has already closed its space by itself.
    if ((!newKeys.length && !gone.length) || gone.some((r) => r.el.style.height === '0px')) return;
    const how = { duration: LIFETIME, easing: 'cubic-bezier(.2, .7, .3, 1)' };
    for (const r of gone) {
      const ghost = r.el.cloneNode(true) as HTMLElement;
      ghost.removeAttribute('data-riga');
      ghost.setAttribute('aria-hidden', 'true');
      ghost.inert = true;
      Object.assign(ghost.style, {
        position: 'absolute',
        top: `${r.top}px`,
        left: `${r.left}px`,
        width: `${r.width}px`,
        margin: '0',
        pointerEvents: 'none',
      });
      el.append(ghost);
      const a = ghost.animate([{ opacity: 1 }, { opacity: 0, transform: 'scale(.97)' }], { ...how, fill: 'forwards' });
      a.onfinish = a.oncancel = () => ghost.remove();
    }
    for (const [k, { el: r, top }] of rows) {
      const from = p.rows.get(k)?.top;
      if (newKeys.includes(k))
        r.animate(
          [
            { opacity: 0, transform: 'translateY(-12px)' },
            { opacity: 1, transform: 'none' },
          ],
          how,
        );
      else if (from !== undefined && from !== top && Math.min(from, top) < bottom)
        r.animate([{ transform: `translateY(${from - top}px)` }, { transform: 'none' }], how);
    }
  }, [ref, view, keys]);
}
