import { useMemo } from 'react';
import { pinch } from '../../appearance/pinch';
import { buildSrcdoc, type RenderMode, type RenderPalette } from '../../../../shared/srcdoc';
import { rewriteMailtoLinks } from '../../writing/mailto';
import { tr } from '../../core/language';
import { SIZES, useSizeChoice } from '../../appearance/textSize';

function palette(): RenderPalette {
  const s = getComputedStyle(document.documentElement);
  const v = (name: string) => s.getPropertyValue(name).trim();
  return {
    background: v('--message-bg'),
    text: v('--text'),
    muted: v('--muted'),
    link: v('--link'),
    border: v('--border-strong'),
  };
}

/** The dark theme's, for a message seen on dark while the page is light. */
const NIGHT: RenderPalette = {
  background: '#1a1b1f',
  text: '#f3f4f8',
  muted: '#9195a2',
  link: '#7db3ff',
  border: '#40424b',
};

/**
 * Renders sanitized message HTML in a sandboxed iframe: no scripts, no forms, no top navigation. Links open in a new tab
 * (allow-popups) without an opener. Clicks inside the scriptless frame can't be caught, so mailto:
 * links instead point at Posta's own composer (in a new tab). A CSP inside the document blocks
 * every network request; remote images, when allowed, arrive already inlined as data: URIs.
 *
 * The frame shares our origin, only so that the page can follow two fingers on it (see pinch.ts):
 * scripts stay forbidden by the sandbox and by the CSP, so nothing inside the message can make use of it.
 */
export const SANDBOX = 'allow-popups allow-popups-to-escape-sandbox allow-same-origin';

export function MessageFrame({
  html,
  css,
  mode,
  designed,
  themeKey,
  queue,
}: {
  html: string;
  css: string;
  mode: RenderMode;
  designed: boolean;
  themeKey: string;
  /** Room at the end for the reply buttons, which float over the message. */ queue?: number;
}) {
  const scale = SIZES[useSizeChoice()];
  const srcDoc = useMemo(
    () =>
      buildSrcdoc({
        html: rewriteMailtoLinks(html, globalThis.location?.origin ?? ''),
        css,
        mode,
        designed,
        palette: mode === 'dark' && themeKey === 'light' ? NIGHT : palette(),
        scale,
        queue,
      }),
    // themeKey forces a rebuild when the app theme changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [html, css, mode, designed, themeKey, scale, queue],
  );
  return (
    <iframe
      className="msg-frame"
      title={tr`Contenuto del messaggio`}
      sandbox={SANDBOX}
      onLoad={(e) => {
        const d = e.currentTarget.contentDocument;
        if (d) pinch(d, scale);
      }}
      referrerPolicy="no-referrer"
      srcDoc={srcDoc}
    />
  );
}
