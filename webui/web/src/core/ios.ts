import { currentEnvironment } from './environment';
import { daSchermo } from '../appearance/uiSize';

/** What iPhones and iPads do differently from the other browsers. */
const { ios, standalone, app } = typeof window === 'undefined' ? { ios: false, standalone: false, app: false } : currentEnvironment();
export const IOS = ios;
/** Opened from the Home Screen: full screen, without Safari's buttons. */
export const IOS_HOME = ios && standalone;
/** In Safari it works, but alerts only arrive from the Home Screen. */
export const IOS_DA_INSTALLARE = ios && !standalone && !app;

/** Bigger than this it is a keyboard, not Safari's bar coming and going or the small bar of an external keyboard. */
const TASTIERA = 120;
/** Less than this and the fields and buttons of a new message don't fit together. */
const STRETTA = 340;
export interface Vista { alta: number; su: number }
/** The part of the page left visible by the keyboard, or null when there is no keyboard. Zoomed in, sizes say nothing about it. */
export function sopraTastiera(pagina: number, v: { height: number; offsetTop: number; scale: number }): Vista | null {
  if (v.scale > 1.05 || pagina - v.height < TASTIERA) return null;
  return { alta: Math.round(v.height), su: Math.max(0, Math.round(v.offsetTop)) };
}

/**
 * The keyboard covers the page instead of shrinking it: whoever writes wouldn't see "Send".
 * The style sheet moves what is open above it (see `data-tastiera`).
 */
export function seguiTastiera(w: Window = window) {
  const v = w.visualViewport;
  if (!v) return;
  const e = w.document.documentElement;
  const giro = () => {
    const x = sopraTastiera(e.clientHeight, v);
    e.toggleAttribute('data-tastiera', !!x);
    e.toggleAttribute('data-stretta', !!x && x.alta < STRETTA);
    if (!x) return;
    e.style.setProperty('--vista-alta', `${daSchermo(x.alta)}px`);
    e.style.setProperty('--vista-su', `${daSchermo(x.su)}px`);
  };
  v.addEventListener('resize', giro);
  v.addEventListener('scroll', giro);
}

/** From here iOS goes back or forward a page: a message mustn't be archived at the same time. */
const BORDO = 24;
export const dalBordo = (x: number, larga: number, casa = IOS) => casa && (x < BORDO || x > larga - BORDO);

type Condivide = Pick<Navigator, 'share' | 'canShare'>;
/**
 * From the Home Screen there are no downloads to look into: the iOS sheet asks where to save the file, or which app to
 * send it to. `altrimenti`: the ordinary way, where the sheet isn't available or too much time passed since the tap.
 */
export async function salvaConFoglio(blob: Blob, nome: string, altrimenti: () => void, nav: Condivide = navigator) {
  const f = new File([blob], nome, { type: blob.type });
  if (!nav.canShare?.({ files: [f] })) return altrimenti();
  try {
    await nav.share({ files: [f] });
  } catch (e) {
    // Closed without choosing: it's an answer too.
    if ((e as Error).name !== 'AbortError') altrimenti();
  }
}
