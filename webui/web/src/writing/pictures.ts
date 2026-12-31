/**
 * Where a picture stands in the text: on a line of its own, or with the text around it, and moving it elsewhere.
 *
 * Like `formatting.ts` it knows nothing of React, so the PC program can use it too. A message is text, not a sheet:
 * a picture can stand between two words or two lines, never at a free point, or the other programs would lose it.
 */

export type Place = 'left' | 'center' | 'right' | 'wrapLeft' | 'wrapRight';
type Editor = HTMLElement;

const BLOCKS = 'div, p, li, td, th, h1, h2, h3, h4, blockquote, center';
/** A block can't stand inside these: they are split in two. */
const SPLIT = /^(P|H[1-4])$/;
/** They stay even when empty. */
const FIXED = /^(TD|TH|LI)$/;
const MARGIN = { wrapLeft: '4px 14px 8px 0px', wrapRight: '4px 0px 8px 14px' };

/** What moves: the picture, with its link if that holds nothing else. */
export function unit(image: HTMLImageElement): HTMLElement {
  const a = image.closest('a');
  return a && !a.textContent!.trim() && a.querySelectorAll('img').length === 1 ? a : image;
}
const things = (e: Element) => e.querySelectorAll('img, table, hr').length;
const empty = (e: Element) => !e.textContent!.trim() && !things(e);
function blockOf(root: Editor, n: Node): HTMLElement {
  const b = (n.nodeType === 1 ? (n as Element) : n.parentElement)?.closest<HTMLElement>(BLOCKS);
  return b && root.contains(b) ? b : root;
}
/** The line that holds only this picture, if there is one. */
function lineOf(root: Editor, image: HTMLImageElement): HTMLElement | null {
  const b = blockOf(root, unit(image).parentElement!);
  return b !== root && !b.classList.contains('posta-firma') && !b.textContent!.trim() && things(b) === 1 ? b : null;
}
/** Whoever saves the message has to know. */
const changed = (root: Editor) => root.dispatchEvent(new Event('input', { bubbles: true }));

export function placeOf(root: Editor, image: HTMLImageElement): Place {
  const side = image.style.float || image.getAttribute('align');
  if (side === 'left') return 'wrapLeft';
  if (side === 'right') return 'wrapRight';
  const at = lineOf(root, image)?.style.textAlign;
  return at === 'center' || at === 'right' ? at : 'left';
}

/** Takes the picture out of the text it stands in. */
function ownLine(root: Editor, image: HTMLImageElement): HTMLElement {
  const u = unit(image);
  const b = blockOf(root, u.parentElement!);
  const line = root.ownerDocument.createElement('div');
  if (b !== root && SPLIT.test(b.tagName)) {
    const r = root.ownerDocument.createRange();
    r.setStartAfter(u);
    r.setEnd(b, b.childNodes.length);
    const rest = b.cloneNode(false) as HTMLElement;
    rest.append(r.extractContents());
    b.after(line, rest);
    line.append(u);
    for (const x of [b, rest]) if (empty(x)) x.remove();
  } else {
    let top: Element = u;
    while (top.parentElement !== b) top = top.parentElement!;
    top.after(line);
    line.append(u);
    if (top !== u && empty(top)) top.remove();
  }
  // Or one couldn't go on writing below.
  if (!line.nextSibling) line.after(newLine(root));
  return line;
}
function newLine(root: Editor): HTMLElement {
  const d = root.ownerDocument.createElement('div');
  d.append(root.ownerDocument.createElement('br'));
  return d;
}

/** The attributes are for Outlook, which doesn't read the style. */
export function place(root: Editor, image: HTMLImageElement, how: Place) {
  image.style.removeProperty('float');
  image.style.removeProperty('margin');
  image.removeAttribute('align');
  let line = lineOf(root, image);
  if (how === 'wrapLeft' || how === 'wrapRight') {
    const side = how === 'wrapLeft' ? 'left' : 'right';
    image.style.setProperty('float', side);
    image.style.margin = MARGIN[how];
    image.setAttribute('align', side);
    // Alone on its line it would have nothing around: it joins the text below.
    const next = line?.nextElementSibling;
    if (line && next && /^(DIV|P)$/.test(next.tagName) && !next.classList.contains('posta-firma') && !things(next)) {
      next.prepend(unit(image));
      line.remove();
    } else if (line) alignLine(line, 'left');
  } else {
    line ??= ownLine(root, image);
    alignLine(line, how);
  }
  changed(root);
}
function alignLine(line: HTMLElement, to: 'left' | 'center' | 'right') {
  if (to === 'left') {
    line.style.removeProperty('text-align');
    line.removeAttribute('align');
    if (!line.getAttribute('style')) line.removeAttribute('style');
  } else {
    line.style.textAlign = to;
    line.setAttribute('align', to);
  }
}

/** The place in the text under a point of the screen. */
export function caretAt(doc: Document, x: number, y: number): Range | null {
  const d = doc as Document & {
    caretPositionFromPoint?: (x: number, y: number) => { offsetNode: Node; offset: number } | null;
  };
  const p = d.caretPositionFromPoint?.(x, y);
  if (!p) return doc.caretRangeFromPoint?.(x, y) ?? null;
  const r = doc.createRange();
  r.setStart(p.offsetNode, p.offset);
  return r;
}
/** Where the picture would go, dropped there. One with its own line goes between two lines, the others between two letters. */
export function dropPoint(root: Editor, image: HTMLImageElement, x: number, y: number): Range | null {
  const r = caretAt(root.ownerDocument, x, y);
  if (!r || !root.contains(r.startContainer) || unit(image).contains(r.startContainer)) return null;
  const n = r.startContainer;
  if (/^(IMG|BR|HR)$/.test(n.nodeName)) r.setStartBefore(n);
  r.collapse(true);
  const line = lineOf(root, image);
  if (!line || image.style.float) return r;
  const b = blockOf(root, r.startContainer);
  if (b === root || FIXED.test(b.tagName) || b === line) return r;
  const { top, height } = b.getBoundingClientRect();
  if (y < top + height / 2) r.setStartBefore(b);
  else r.setStartAfter(b);
  r.collapse(true);
  return r;
}
/** Moves it there, keeping how it stood. */
export function moveTo(root: Editor, image: HTMLImageElement, to: Range) {
  const how = placeOf(root, image);
  const line = lineOf(root, image);
  to.insertNode(unit(image));
  if (line && empty(line)) {
    if (FIXED.test(line.tagName)) line.replaceChildren(root.ownerDocument.createElement('br'));
    else line.remove();
  }
  root.normalize();
  if (line && !FIXED.test(line.tagName)) place(root, image, how);
  else changed(root);
}
export function removePicture(root: Editor, image: HTMLImageElement) {
  const line = lineOf(root, image);
  unit(image).remove();
  if (line && empty(line)) line.replaceChildren(root.ownerDocument.createElement('br'));
  changed(root);
}
