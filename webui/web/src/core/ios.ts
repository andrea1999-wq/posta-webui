import { currentEnvironment } from './environment';
import { fromScreen } from '../appearance/uiSize';

/** What iPhones and iPads do differently from the other browsers. */
const { ios, standalone, app } =
  typeof window === 'undefined' ? { ios: false, standalone: false, app: false } : currentEnvironment();
export const IOS = ios;
/** Opened from the Home Screen: full screen, without Safari's buttons. */
export const IOS_HOME = ios && standalone;
/** In Safari it works, but alerts only arrive from the Home Screen. */
export const IOS_TO_INSTALL = ios && !standalone && !app;

/** Bigger than this it is a keyboard, not Safari's bar coming and going or the small bar of an external keyboard. */
const KEYBOARD = 120;
/** Less than this and the fields and buttons of a new message don't fit together. */
const NARROW = 340;
export interface View {
  tall: number;
  top: number;
}
/** The part of the page left visible by the keyboard, or null when there is no keyboard. Zoomed in, sizes say nothing about it. */
export function aboveKeyboard(page: number, v: { height: number; offsetTop: number; scale: number }): View | null {
  if (v.scale > 1.05 || page - v.height < KEYBOARD) return null;
  return { tall: Math.round(v.height), top: Math.max(0, Math.round(v.offsetTop)) };
}

/**
 * The keyboard covers the page instead of shrinking it: whoever writes wouldn't see "Send".
 * The style sheet moves what is open above it (see `data-tastiera`).
 */
export function followKeyboard(w: Window = window) {
  const v = w.visualViewport;
  if (!v) return;
  const e = w.document.documentElement;
  const update = () => {
    const x = aboveKeyboard(e.clientHeight, v);
    e.toggleAttribute('data-tastiera', !!x);
    e.toggleAttribute('data-stretta', !!x && x.tall < NARROW);
    if (!x) return;
    e.style.setProperty('--vista-alta', `${fromScreen(x.tall)}px`);
    e.style.setProperty('--vista-su', `${fromScreen(x.top)}px`);
  };
  v.addEventListener('resize', update);
  v.addEventListener('scroll', update);
}

/** From here iOS goes back or forward a page: a message mustn't be archived at the same time. */
const EDGE = 24;
export const fromEdge = (x: number, width: number, home = IOS) => home && (x < EDGE || x > width - EDGE);

type Shares = Pick<Navigator, 'share' | 'canShare'>;
/**
 * From the Home Screen there are no downloads to look into: the iOS sheet asks where to save the file, or which app to
 * send it to. `otherwise`: the ordinary way, where the sheet isn't available or too much time passed since the tap.
 */
export async function saveWithSheet(blob: Blob, name: string, otherwise: () => void, nav: Shares = navigator) {
  const f = new File([blob], name, { type: blob.type });
  if (!nav.canShare?.({ files: [f] })) return otherwise();
  try {
    await nav.share({ files: [f] });
  } catch (e) {
    // Closed without choosing: it's an answer too.
    if ((e as Error).name !== 'AbortError') otherwise();
  }
}
