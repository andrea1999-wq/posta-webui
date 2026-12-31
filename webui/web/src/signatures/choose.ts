import type { Signature, SignatureUse } from '../../../shared/types';

export type Kind = 'fresh' | 'reply';
export const USE: SignatureUse = { line: true, photo: 800, boxes: {} };

/** Those a mailbox can use: its own, and those for all. `account` empty: only those for all. */
export const usable = (all: Signature[], account: string) =>
  all.filter((s) => !s.template && (s.accountId === null || s.accountId === account));

/** The one that goes by itself under a message. One since deleted, or moved to another mailbox, counts as not chosen. */
export function signatureFor(all: Signature[], use: SignatureUse, account: string, kind: Kind): Signature | null {
  const mine = usable(all, account);
  const steps: [string, Kind][] = [
    [account, 'fresh'],
    ['', 'fresh'],
  ];
  if (kind === 'reply') steps.unshift([account, 'reply'], ['', 'reply']);
  for (const [box, k] of steps) {
    const id = use.boxes[box]?.[k];
    if (id === '') return null;
    const s = id && mine.find((x) => x.id === id);
    if (s) return s;
  }
  return null;
}

/** What goes under the text. Without a signature its place stays, so that one can be put there later. */
export const blockOf = (s: Signature | null, line: boolean) =>
  `<div class="posta-firma">${s ? (line ? '<div>-- </div>' : '') + s.html : ''}</div>`;
export function signatureBlock(
  all: Signature[] | undefined,
  use: SignatureUse | null | undefined,
  account: string,
  kind: Kind,
): string {
  return blockOf(signatureFor(all ?? [], use ?? USE, account, kind), (use ?? USE).line);
}

const ours = (editor: HTMLElement) => editor.querySelector<HTMLElement>('.posta-firma');
/** Only what one reads and sees: a message taken up again has the same signature written a little differently. */
const looksOf = (e: Element) => `${e.textContent!.replace(/\s+/g, ' ').trim()}|${e.querySelectorAll('img').length}`;

/** Puts this block in place of the signature there is, or where one would go. */
export function swapSignature(editor: HTMLElement, block: string) {
  const old = ours(editor);
  const box = editor.ownerDocument.createElement('div');
  box.innerHTML = block;
  const next = box.firstElementChild!;
  if (old) return old.replaceWith(next);
  // In a reply above the quote and the line that introduces it.
  const quote = editor.querySelector(':scope > blockquote[type="cite"]');
  if (quote) (quote.previousElementSibling ?? quote).before(next);
  else editor.append(next);
}
/** Changing mailbox while writing changes the signature, unless it was edited, or another one was chosen. */
export function followMailbox(editor: HTMLElement, before: string, after: string) {
  const old = ours(editor);
  const box = editor.ownerDocument.createElement('div');
  box.innerHTML = before;
  if (old && before !== after && looksOf(old) === looksOf(box)) swapSignature(editor, after);
}
