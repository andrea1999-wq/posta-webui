import { write } from '../core/dialogs';
import { tr } from '../core/language';

/** Asks for an address and puts it on the text, or on the picture, chosen in the editor. */
export async function askLink(editor: HTMLElement | null, onError: (t: string) => void) {
  // While typing the address the text selection is lost: it's restored afterwards.
  const sel = window.getSelection();
  const where = sel?.rangeCount && editor?.contains(sel.anchorNode) ? sel.getRangeAt(0).cloneRange() : null;
  const url = await write(tr`Indirizzo del link`, 'https://…', tr`Aggiungi`);
  if (!url) return;
  editor?.focus();
  if (where) {
    sel!.removeAllRanges();
    sel!.addRange(where);
  }
  if (!/^(https?:\/\/|mailto:|tel:)/i.test(url.trim()))
    return onError(tr`I link devono iniziare con https://, http://, mailto: o tel:`);
  document.execCommand('createLink', false, url.trim());
}
