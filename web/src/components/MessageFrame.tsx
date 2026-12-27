import { useMemo } from 'react';
import { buildSrcdoc, type RenderMode, type RenderPalette } from '../../../shared/srcdoc';
import { rewriteMailtoLinks } from '../mailto';
import { pizzico } from '../pinch';
import { tr } from '../language';
import { DIMENSIONI, useDimensione } from '../textSize';

function palette(): RenderPalette {
  const s = getComputedStyle(document.documentElement);
  const v = (name: string) => s.getPropertyValue(name).trim();
  return { background: v('--message-bg'), text: v('--text'), muted: v('--muted'), link: v('--link'), border: v('--border-strong') };
}

/** The dark theme's, for a message seen on dark while the page is light. */
const NOTTE: RenderPalette = { background: '#1a1b1f', text: '#f3f4f8', muted: '#9195a2', link: '#7db3ff', border: '#40424b' };

/**
 * Renders sanitized message HTML in a sandboxed iframe: no scripts, no forms, no top navigation. Links open in a new tab
 * (allow-popups) without an opener. Clicks inside the scriptless frame can't be caught, so mailto:
 * links instead point at Posta's own composer (in a new tab). A CSP inside the document blocks
 * every network request; remote images, when allowed, arrive already inlined as data: URIs.
 *
 * The frame shares our origin only so that the page can follow two fingers, or Ctrl and the wheel, on it (pinch.ts):
 * the sandbox and the CSP both forbid scripts, so nothing inside the message can make use of it. Never add allow-scripts.
 */
export const SANDBOX = 'allow-popups allow-popups-to-escape-sandbox allow-same-origin';

export function MessageFrame({ html, css, mode, designed, themeKey }: { html: string; css: string; mode: RenderMode; designed: boolean; themeKey: string }) {
  const scala = DIMENSIONI[useDimensione()];
  const srcDoc = useMemo(
    () => buildSrcdoc({ html: rewriteMailtoLinks(html, globalThis.location?.origin ?? ''), css, mode, designed, palette: mode === 'dark' && themeKey === 'light' ? NOTTE : palette(), scala }),
    // themeKey forces a rebuild when the app theme changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [html, css, mode, designed, themeKey, scala],
  );
  return (
    <iframe
      className="msg-frame"
      title={tr`Contenuto del messaggio`}
      sandbox={SANDBOX}
      onLoad={(e) => {
        const d = e.currentTarget.contentDocument;
        if (d) pizzico(d, scala);
      }}
      referrerPolicy="no-referrer"
      srcDoc={srcDoc}
    />
  );
}
