import { escapeHtml } from '../core/util';

/** Where one's own text ends: the links to big files, the signature, or the quote with the line that introduces it. */
function edge(editor: HTMLElement): Element | null {
  const quote = editor.querySelector(':scope > blockquote[type="cite"]');
  const ours = '[data-file], .posta-firma, [data-firma]';
  return (
    [...editor.children].find((x) => x.matches(ours) || x.querySelector(ours)) ??
    (quote && (quote.previousElementSibling ?? quote))
  );
}
function mine(editor: HTMLElement): ChildNode[] {
  const end = edge(editor);
  const all = [...editor.childNodes];
  return end ? all.slice(0, all.indexOf(end)) : all;
}
/** What was written so far, as plain text: neither the signature nor other people's words. */
export function writtenSoFar(editor: HTMLElement): string {
  return mine(editor)
    .map((n) => {
      const c = n.cloneNode(true);
      if (c instanceof Element) c.querySelectorAll('br').forEach((b) => b.replaceWith('\n'));
      return c.nodeName === 'BR' ? '' : (c.textContent ?? '');
    })
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}
/** Plain text in place of one's own; pictures go under it, the signature and the quote stay where they are. */
export function putText(editor: HTMLElement, text: string) {
  const end = edge(editor);
  const old = mine(editor);
  const pictures = old.flatMap((n) =>
    n instanceof HTMLImageElement ? [n] : n instanceof Element ? [...n.querySelectorAll('img')] : [],
  );
  const box = editor.ownerDocument.createElement('div');
  box.innerHTML = text
    .trim()
    .split(/\n{2,}/)
    .map((p) => `<p>${escapeHtml(p).replace(/\n/g, '<br>')}</p>`)
    .join('');
  for (const i of pictures) {
    const p = editor.ownerDocument.createElement('p');
    p.append(i);
    box.append(p);
  }
  for (const n of old) n.remove();
  for (const n of [...box.childNodes]) editor.insertBefore(n, end);
}
/** Ready-made blocks where the cursor is, or before one's own text; never inside the signature or the quote. Gives where to go on writing. */
export function putHtml(editor: HTMLElement, html: string, at: Range | null): ChildNode | null {
  const own = mine(editor);
  const box = editor.ownerDocument.createElement('div');
  box.innerHTML = html;
  const fresh = [...box.childNodes];
  const here = at && own.find((n) => n === at.startContainer || n.contains(at.startContainer));
  const empty = (n: ChildNode) =>
    !n.textContent?.trim() && !(n instanceof HTMLImageElement) && !(n instanceof Element && n.querySelector('img'));
  // The empty line one starts from isn't left above.
  const place = here ?? (own[0] && empty(own[0]) ? own[0] : null);
  if (place && empty(place)) {
    for (const n of fresh) editor.insertBefore(n, place);
    place.remove();
  } else {
    const next = place ? place.nextSibling : (own[0] ?? edge(editor));
    for (const n of fresh) editor.insertBefore(n, next);
  }
  return fresh.at(-1) ?? null;
}
