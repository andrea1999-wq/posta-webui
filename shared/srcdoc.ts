/**
 * Builds the document loaded into the sandboxed message iframe (via srcdoc).
 *
 * The iframe is created with `sandbox="allow-popups allow-popups-to-escape-sandbox"`: no scripts,
 * no same-origin access, no forms, no top navigation. The CSP below is a second, independent
 * layer: even if markup slipped through sanitization, nothing may load except inline styles and
 * data: images. The frame makes no network requests at all (remote images, when allowed, are
 * fetched by the server and inlined), so it also works behind cookie-based auth proxies.
 */

import { scurisciCss, scurisciHtml } from './darkMode';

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
  scala?: number;
  /** For the printer: the title (also the name of the PDF) and what goes above the message, already HTML. */
  stampa?: { titolo: string; testata: string };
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
  /* Not "anywhere": a narrow table would put one letter per line. The server marks what may break anywhere. */
  overflow-wrap: break-word; }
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
  return '';
}

/**
 * The sheet under the message. It comes before the message's own style: a message that brings its
 * background and its text colour must keep both, or white text would end up on a white sheet.
 */
function sheetCss(background: string, text: string, link: string, scheme: 'light' | 'dark'): string {
  return `
html { background: ${color(background)}; color: ${color(text)}; color-scheme: ${scheme}; }
a { color: ${color(link)}; }`;
}

/** Viene prima dello stile del messaggio, che può cambiarlo. */
function designedDarkCss(): string {
  return `
/* I marchi scuri su fondo trasparente non devono sparire: un filo chiaro ne segue il contorno. */
img[src^="data:image/png"], img[src^="data:image/gif"], img[src^="data:image/webp"], img[src^="data:image/svg"] { filter: drop-shadow(0 0 0.6px rgba(255, 255, 255, 0.75)); }`;
}

/** On paper: colours as they are, no margins besides the sheet's. */
const PRINT_CSS = '@page { margin: 15mm; } html, body { height: auto !important; overflow: visible !important; } body { padding: 0 !important; -webkit-print-color-adjust: exact; print-color-adjust: exact; }';

export function buildSrcdoc(input: SrcdocInput): string {
  const { mode, palette } = input;
  const adatta = mode === 'dark' && !!input.designed;
  const tinte = { fondo: palette.background, testo: palette.text };
  const html = adatta ? scurisciHtml(input.html, tinte) : input.html;
  const css = adatta ? scurisciCss(input.css, tinte) : input.css;
  // Message styles first, viewer styles last so the dark override wins where intended.
  return `<!doctype html><html><head><meta charset="utf-8">${input.stampa ? `<title>${escapeHtml(input.stampa.titolo)}</title>` : ''}
<meta http-equiv="Content-Security-Policy" content="${escapeAttr(contentSecurityPolicy())}">
<meta name="referrer" content="no-referrer">
<meta name="color-scheme" content="${mode === 'dark' ? 'dark' : 'light'}">
<style>${baseCss(palette)}${mode !== 'dark' ? sheetCss('#ffffff', '#1d1f23', '#1a5fd0', 'light') : adatta ? sheetCss(palette.background, palette.text, palette.link, 'dark') + designedDarkCss() : ''}</style>
<style>${css}</style>
<style>${adatta ? '' : modeCss(mode, palette)}${input.scala && input.scala !== 1 ? `body { zoom: ${Number(input.scala)}; }` : ''}${input.stampa ? PRINT_CSS : ''}</style>
</head><body>${input.stampa?.testata ?? ''}${html}</body></html>`;
}

/** Plain-text bodies are rendered as escaped text; links are made clickable safely. */
export function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
