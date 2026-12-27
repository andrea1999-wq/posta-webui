import { useMemo } from 'react';
import { pizzico } from '../pinch';
import { buildSrcdoc, type RenderMode, type RenderPalette } from '../../../shared/srcdoc';
import { rewriteMailtoLinks } from '../mailto';
import { tr } from '../language';
import { DIMENSIONI, useDimensione } from '../textSize';

function palette(): RenderPalette {
  const s = getComputedStyle(document.documentElement);
  const v = (name: string) => s.getPropertyValue(name).trim();
  return { background: v('--message-bg'), text: v('--text'), muted: v('--muted'), link: v('--link'), border: v('--border-strong') };
}

/**
 * Renders sanitized message HTML in a sandboxed iframe: no scripts, opaque origin (no access to
 * the app, its cookies or storage), no forms, no top navigation. Links open in a new tab
 * (allow-popups) without an opener. Clicks inside the scriptless frame can't be caught, so mailto:
 * links instead point at Posta's own composer (in a new tab). A CSP inside the document blocks
 * every network request; remote images, when allowed, arrive already inlined as data: URIs.
 *
 * On touch screens the frame shares our origin, only so that the page can follow two fingers on it (see pinch.ts):
 * scripts stay forbidden by the sandbox and by the CSP, so nothing inside the message can make use of it.
 */
export const SABBIERA = 'allow-popups allow-popups-to-escape-sandbox';
export const sabbiera = (tocco: boolean): string => (tocco ? `${SABBIERA} allow-same-origin` : SABBIERA);
const aTocco = () => typeof matchMedia === 'function' && matchMedia('(any-pointer: coarse)').matches;

export function MessageFrame({ html, css, mode, designed, themeKey }: { html: string; css: string; mode: RenderMode; designed: boolean; themeKey: string }) {
  const scala = DIMENSIONI[useDimensione()];
  const tocco = useMemo(aTocco, []);
  const srcDoc = useMemo(
    () => buildSrcdoc({ html: rewriteMailtoLinks(html, globalThis.location?.origin ?? ''), css, mode, designed, palette: palette(), scala }),
    // themeKey forces a rebuild when the app theme changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [html, css, mode, designed, themeKey, scala],
  );
  return (
    <iframe
      className="msg-frame"
      title={tr`Contenuto del messaggio`}
      sandbox={sabbiera(tocco)}
      onLoad={(e) => {
        const d = tocco ? e.currentTarget.contentDocument : null;
        if (d) pizzico(d, scala);
      }}
      referrerPolicy="no-referrer"
      srcDoc={srcDoc}
    />
  );
}
