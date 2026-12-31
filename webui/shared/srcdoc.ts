/**
 * Builds the document loaded into the sandboxed message iframe (via srcdoc).
 *
 * The iframe is created with `sandbox="allow-popups allow-popups-to-escape-sandbox"`: no scripts,
 * no same-origin access, no forms, no top navigation. On touch screens the page can reach into the frame,
 * to enlarge the message with two fingers (see web/src/appearance/pinch.ts): scripts stay forbidden there too. The CSP below is a second, independent
 * layer: even if markup slipped through sanitization, nothing may load except inline styles and
 * data: images. The frame makes no network requests at all (remote images, when allowed, are
 * fetched by the server and inlined), so it also works behind cookie-based auth proxies.
 */

import { darkenCss, darkenHtml } from './darkMode';

export type RenderMode = 'light' | 'dark' | 'paper';

export interface RenderPalette {
  background: string;
  text: string;
  muted: string;
  link: string;
  border: string;
}

export interface SrcdocInput {
  html: string;
  css: string;
  mode: RenderMode;
  /** Message with its own design: in the dark its colours are adapted instead of removed. */
  designed?: boolean;
  palette: RenderPalette;
  /** Text size chosen by the reader: multiplies the whole message, pictures included. */
  scale?: number;
  /** Pixels left empty after the message: for the buttons that float over it. */
  queue?: number;
}

export function contentSecurityPolicy(): string {
  return [
    "default-src 'none'",
    'img-src data:',
    "style-src 'unsafe-inline'",
    'font-src data:',
    "form-action 'none'",
    "base-uri 'none'",
    "frame-src 'none'",
    "script-src 'none'",
  ].join('; ');
}

function escapeAttr(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
}

/** Only allow simple colour tokens into the generated CSS. */
function color(c: string): string {
  return /^[#a-z0-9(),.\s%-]+$/i.test(c) ? c : 'inherit';
}

function baseCss(p: RenderPalette): string {
  return `
html { -webkit-text-size-adjust: 100%; }
body { margin: 0; padding: 20px 24px; font: 15px/1.55 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  word-wrap: break-word; overflow-wrap: anywhere; }
/* A narrow column must stay as wide as its longest word: "anywhere" would leave it one letter per line. */
th, td { overflow-wrap: break-word; }
img { max-width: 100%; height: auto; }
/* Images that were blocked or couldn't be loaded keep their size as a neutral placeholder. */
img:not([src]) { display: inline-block; min-width: 1px; min-height: 1px; background: rgba(128, 128, 128, 0.12); }
/* Inline images of a large message, while they load (a spinner) or after they failed. */
img[data-posta-state] { object-fit: none; object-position: center; min-width: 48px; min-height: 48px; max-height: 320px;
  background: rgba(128, 128, 128, 0.12); border-radius: 4px; }
pre { white-space: pre-wrap; }
blockquote { margin: 0.5em 0 0.5em 0.25em; padding-left: 0.9em; border-left: 3px solid ${color(p.border)}; }
table { max-width: 100%; }`;
}

function modeCss(mode: RenderMode, p: RenderPalette): string {
  if (mode === 'dark') {
    // Simple messages: force a readable dark rendering by neutralising the message's colours.
    return `
html, body { background: ${color(p.background)}; color: ${color(p.text)}; color-scheme: dark; }
body * { color: inherit !important; background-color: transparent !important; border-color: ${color(p.border)} !important; }
a, a * { color: ${color(p.link)} !important; }`;
  }
  // light and paper: the message's own design applies on a white sheet.
  return `
html, body { background: #ffffff; color: #1d1f23; color-scheme: light; }
a { color: #1a5fd0; }`;
}

/** Comes before the message's style, which can change it. */
function designedDarkCss(p: RenderPalette): string {
  return `
a { color: ${color(p.link)}; }
/* Dark brands on a transparent background must not vanish: a thin light line follows their outline. */
img[src^="data:image/png"], img[src^="data:image/gif"], img[src^="data:image/webp"], img[src^="data:image/svg"] { filter: drop-shadow(0 0 0.6px rgba(255, 255, 255, 0.75)); }`;
}

/** On a light sheet the message must not notice that the device is dark: it would write in white on white. */
export function withoutDark(css: string): string {
  return css
    .replace(/(?<![\w-])color-scheme\s*:[^;}]*;?/gi, '')
    .replace(/\(\s*prefers-color-scheme\s*:\s*(dark|light)\s*\)/gi, (_, c: string) =>
      c.toLowerCase() === 'dark' ? '(max-width: 0px)' : '(min-width: 0px)',
    );
}

export function buildSrcdoc(input: SrcdocInput): string {
  const { mode, palette } = input;
  const fit = mode === 'dark' && !!input.designed;
  const tints = { background: palette.background, text: palette.text };
  const html = fit ? darkenHtml(input.html, tints) : input.html;
  const css = fit ? darkenCss(input.css, tints) : mode === 'dark' ? input.css : withoutDark(input.css);
  // In the dark the viewer's colours come last and win. On a light sheet they come first: a message with its own
  // background keeps it, or its white text would vanish.
  const ours = mode === 'dark' ? '' : modeCss(mode, palette);
  return `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${escapeAttr(contentSecurityPolicy())}">
<meta name="referrer" content="no-referrer">
<meta name="color-scheme" content="${mode === 'dark' ? 'dark' : 'light'}">
<style>${baseCss(palette)}${ours}${fit ? designedDarkCss(palette) : ''}</style>
<style>${css}</style>
<style>${fit ? `html, body { background: ${color(palette.background)}; color: ${color(palette.text)}; color-scheme: dark; }` : mode === 'dark' ? modeCss(mode, palette) : ''}${input.scale && input.scale !== 1 ? `body { zoom: ${Number(input.scale)}; }` : ''}</style>
${
  input.queue
    ? `<style>html::after { content: ''; display: block; height: ${Number(input.queue)}px; }</style>
`
    : ''
}</head><body>${html}</body></html>`;
}

/** Plain-text bodies are rendered as escaped text; links are made clickable safely. */
export function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
