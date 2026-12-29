import { useLayoutEffect, useRef, type RefObject } from 'react';

/** How long the list takes to make room for new mail. */
export const DURATA = 260;
/** More than this at once is another list, not mail arriving. */
const MASSIME = 12;

/** The rows that have just arrived: above one that was already there. Older ones, added at the end while scrolling, don't count. */
export function arrivate(prima: readonly string[], dopo: readonly string[]): string[] {
  const note = new Set(prima);
  const ultima = dopo.findLastIndex((k) => note.has(k));
  const nuove = dopo.slice(0, Math.max(0, ultima)).filter((k) => !note.has(k));
  return nuove.length > MASSIME ? [] : nuove;
}

/** The rows that have just gone, deleted or moved elsewhere. */
export function sparite(prima: readonly string[], dopo: readonly string[]): string[] {
  const ci = new Set(dopo);
  const via = prima.filter((k) => !ci.has(k));
  return via.length > MASSIME ? [] : via;
}

/** New mail fades in and what is deleted fades out, while the rows below slide to their new place. `vista`: which list it is; when it changes nothing moves. */
export function useArrivi(ref: RefObject<HTMLElement | null>, vista: string, chiavi: string[]) {
  const prima = useRef<{ vista: string; chiavi: string[]; righe: Map<string, { el: HTMLElement; top: number; left: number; width: number }> }>({ vista: '', chiavi: [], righe: new Map() });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const righe = new Map([...el.querySelectorAll<HTMLElement>('[data-riga]')].map((r) => [r.dataset.riga!, { el: r, top: r.offsetTop, left: r.offsetLeft, width: r.offsetWidth }]));
    const p = prima.current;
    prima.current = { vista, chiavi, righe };
    if (p.vista !== vista || !p.chiavi.length || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const alto = el.scrollTop;
    const fondo = alto + el.clientHeight;
    // Whoever has scrolled down sees nothing arrive: the browser holds the place.
    const nuove = alto > 200 ? [] : arrivate(p.chiavi, chiavi);
    const via = sparite(p.chiavi, chiavi).flatMap((k) => p.righe.get(k) ?? []).filter((r) => r.top < fondo && !r.el.isConnected);
    // A row swiped away has already closed its space by itself.
    if ((!nuove.length && !via.length) || via.some((r) => r.el.style.height === '0px')) return;
    const come = { duration: DURATA, easing: 'cubic-bezier(.2, .7, .3, 1)' };
    for (const r of via) {
      const ombra = r.el.cloneNode(true) as HTMLElement;
      ombra.removeAttribute('data-riga');
      ombra.setAttribute('aria-hidden', 'true');
      ombra.inert = true;
      Object.assign(ombra.style, { position: 'absolute', top: `${r.top}px`, left: `${r.left}px`, width: `${r.width}px`, margin: '0', pointerEvents: 'none' });
      el.append(ombra);
      const a = ombra.animate([{ opacity: 1 }, { opacity: 0, transform: 'scale(.97)' }], { ...come, fill: 'forwards' });
      a.onfinish = a.oncancel = () => ombra.remove();
    }
    for (const [k, { el: r, top }] of righe) {
      const da = p.righe.get(k)?.top;
      if (nuove.includes(k)) r.animate([{ opacity: 0, transform: 'translateY(-12px)' }, { opacity: 1, transform: 'none' }], come);
      else if (da !== undefined && da !== top && Math.min(da, top) < fondo) r.animate([{ transform: `translateY(${da - top}px)` }, { transform: 'none' }], come);
    }
  }, [ref, vista, chiavi]);
}
