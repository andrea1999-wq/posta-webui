/**
 * Two fingers, on the screen or on the touchpad, enlarge the message and nothing else: the page around it stays still (see index.html and styles/base.css).
 * The message's frame runs no scripts, so it's the page that listens inside it.
 */
export const ZOOM = { min: 0.5, max: 4 } as const;
export const withinZoom = (z: number): number => Math.min(ZOOM.max, Math.max(ZOOM.min, z));
/** Where to scroll so that what is under the fingers stays there: `point` from the edge of the frame. */
export const newScroll = (scrolled: number, point: number, before: number, after: number): number =>
  ((scrolled + point) * after) / before - point;

type Finger = { clientX: number; clientY: number };
const distance = (a: Finger, b: Finger) => Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);

/** A pinch on a touchpad arrives as a wheel with Ctrl held; a mouse wheel moves by much bigger steps. */
export const withWheel = (zoom: number, delta: number, mode: number): number => {
  const d = mode === 1 ? delta * 16 : mode === 2 ? delta * 100 : delta;
  return withinZoom(zoom * Math.exp(-Math.max(-25, Math.min(25, d)) / 100));
};

/** `base`: the text size already applied to the message. */
export function pinch(d: Document, base: number): void {
  let zoom = 1;
  let from: { distance: number; zoom: number } | null = null;
  let gesture = 1;
  let wait = 0;
  const put = (z: number, x: number, y: number) => {
    const s = d.scrollingElement;
    if (!s || !d.body || z === zoom) return;
    // As wide as it was: it grows like under a lens, instead of wrapping again with the pictures as small as before.
    if (zoom === 1) d.body.style.setProperty('width', d.defaultView!.getComputedStyle(d.body).width, 'important');
    if (z === 1) d.body.style.removeProperty('width');
    const [sx, sy] = [newScroll(s.scrollLeft, x, zoom, z), newScroll(s.scrollTop, y, zoom, z)];
    zoom = z;
    d.body.style.setProperty('zoom', String(base * z));
    s.scrollLeft = sx;
    s.scrollTop = sy;
  };
  d.addEventListener(
    'touchstart',
    (e) => {
      from = e.touches.length === 2 ? { distance: distance(e.touches[0]!, e.touches[1]!), zoom } : null;
    },
    { passive: true },
  );
  d.addEventListener(
    'touchmove',
    (e) => {
      if (!from || e.touches.length !== 2) return;
      e.preventDefault();
      const [a, b, start] = [e.touches[0]!, e.touches[1]!, from];
      const z = withinZoom((start.zoom * distance(a, b)) / Math.max(1, start.distance));
      const [x, y] = [(a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2];
      cancelAnimationFrame(wait);
      wait = requestAnimationFrame(() => put(z, x, y));
    },
    { passive: false },
  );
  d.addEventListener(
    'touchend',
    () => {
      from = null;
    },
    { passive: true },
  );
  d.addEventListener(
    'wheel',
    (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      put(withWheel(zoom, e.deltaY, e.deltaMode), e.clientX, e.clientY);
    },
    { passive: false },
  );
  // Safari on a Mac has events of its own.
  type Gesture = Event & Finger & { scale: number };
  d.addEventListener(
    'gesturestart',
    (e) => {
      e.preventDefault();
      gesture = zoom;
    },
    { passive: false },
  );
  d.addEventListener(
    'gesturechange',
    (e) => {
      e.preventDefault();
      if (!from) put(withinZoom(gesture * (e as Gesture).scale), (e as Gesture).clientX, (e as Gesture).clientY);
    },
    { passive: false },
  );
}

/** The page around stays as it is: iPhones ignore its request not to be enlarged, computers enlarge it from the touchpad. Ctrl with + and − still works. */
export function stopPageZoom(): void {
  for (const k of ['gesturestart', 'gesturechange'])
    document.addEventListener(k, (e) => e.preventDefault(), { passive: false });
  document.addEventListener(
    'wheel',
    (e) => {
      if (e.ctrlKey) e.preventDefault();
    },
    { passive: false },
  );
}
