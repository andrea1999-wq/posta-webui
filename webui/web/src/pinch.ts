/**
 * Two fingers enlarge the message and nothing else: the page around it stays still (see index.html and styles.css).
 * The message's frame runs no scripts, so it's the page that listens to the touches inside it.
 */
export const ZOOM = { min: 1, max: 4 } as const;
export const entroZoom = (z: number): number => Math.min(ZOOM.max, Math.max(ZOOM.min, z));
/** Where to scroll so that what is under the fingers stays there: `punto` from the edge of the frame. */
export const nuovoScorrimento = (scorso: number, punto: number, prima: number, dopo: number): number => ((scorso + punto) * dopo) / prima - punto;

type Dito = { clientX: number; clientY: number };
const distanza = (a: Dito, b: Dito) => Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);

/** `base`: the text size already applied to the message. */
export function pizzico(d: Document, base: number): void {
  let zoom = 1;
  let da: { distanza: number; zoom: number } | null = null;
  let attesa = 0;
  const metti = (z: number, x: number, y: number) => {
    const s = d.scrollingElement;
    if (!s || !d.body || z === zoom) return;
    const [sx, sy] = [nuovoScorrimento(s.scrollLeft, x, zoom, z), nuovoScorrimento(s.scrollTop, y, zoom, z)];
    zoom = z;
    d.body.style.setProperty('zoom', String(base * z));
    s.scrollLeft = sx;
    s.scrollTop = sy;
  };
  d.addEventListener('touchstart', (e) => {
    da = e.touches.length === 2 ? { distanza: distanza(e.touches[0]!, e.touches[1]!), zoom } : null;
  }, { passive: true });
  d.addEventListener('touchmove', (e) => {
    if (!da || e.touches.length !== 2) return;
    e.preventDefault();
    const [a, b, inizio] = [e.touches[0]!, e.touches[1]!, da];
    const z = entroZoom((inizio.zoom * distanza(a, b)) / Math.max(1, inizio.distanza));
    const [x, y] = [(a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2];
    cancelAnimationFrame(attesa);
    attesa = requestAnimationFrame(() => metti(z, x, y));
  }, { passive: false });
  d.addEventListener('touchend', () => { da = null; }, { passive: true });
}

/** iPhones ignore the page's request not to be enlarged. */
export function fermaZoomPagina(): void {
  for (const k of ['gesturestart', 'gesturechange']) document.addEventListener(k, (e) => e.preventDefault(), { passive: false });
}
