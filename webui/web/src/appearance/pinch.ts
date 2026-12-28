/**
 * Two fingers, on the screen or on the touchpad, enlarge the message and nothing else: the page around it stays still (see index.html and styles/base.css).
 * The message's frame runs no scripts, so it's the page that listens inside it.
 */
export const ZOOM = { min: 0.5, max: 4 } as const;
export const entroZoom = (z: number): number => Math.min(ZOOM.max, Math.max(ZOOM.min, z));
/** Where to scroll so that what is under the fingers stays there: `punto` from the edge of the frame. */
export const nuovoScorrimento = (scorso: number, punto: number, prima: number, dopo: number): number => ((scorso + punto) * dopo) / prima - punto;

type Dito = { clientX: number; clientY: number };
const distanza = (a: Dito, b: Dito) => Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);

/** A pinch on a touchpad arrives as a wheel with Ctrl held; a mouse wheel moves by much bigger steps. */
export const conRotella = (zoom: number, delta: number, modo: number): number => {
  const d = modo === 1 ? delta * 16 : modo === 2 ? delta * 100 : delta;
  return entroZoom(zoom * Math.exp(-Math.max(-25, Math.min(25, d)) / 100));
};

/** `base`: the text size already applied to the message. */
export function pizzico(d: Document, base: number): void {
  let zoom = 1;
  let da: { distanza: number; zoom: number } | null = null;
  let gesto = 1;
  let attesa = 0;
  const metti = (z: number, x: number, y: number) => {
    const s = d.scrollingElement;
    if (!s || !d.body || z === zoom) return;
    // As wide as it was: it grows like under a lens, instead of wrapping again with the pictures as small as before.
    if (zoom === 1) d.body.style.setProperty('width', d.defaultView!.getComputedStyle(d.body).width, 'important');
    if (z === 1) d.body.style.removeProperty('width');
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
  d.addEventListener('wheel', (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    metti(conRotella(zoom, e.deltaY, e.deltaMode), e.clientX, e.clientY);
  }, { passive: false });
  // Safari on a Mac has events of its own.
  type Gesto = Event & Dito & { scale: number };
  d.addEventListener('gesturestart', (e) => { e.preventDefault(); gesto = zoom; }, { passive: false });
  d.addEventListener('gesturechange', (e) => {
    e.preventDefault();
    if (!da) metti(entroZoom(gesto * (e as Gesto).scale), (e as Gesto).clientX, (e as Gesto).clientY);
  }, { passive: false });
}

/** The page around stays as it is: iPhones ignore its request not to be enlarged, computers enlarge it from the touchpad. Ctrl with + and − still works. */
export function fermaZoomPagina(): void {
  for (const k of ['gesturestart', 'gesturechange']) document.addEventListener(k, (e) => e.preventDefault(), { passive: false });
  document.addEventListener('wheel', (e) => { if (e.ctrlKey) e.preventDefault(); }, { passive: false });
}
