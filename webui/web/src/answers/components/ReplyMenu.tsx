import { MessageSquareText } from 'lucide-react';
import type { RefObject } from 'react';
import { api } from '../../core/api';
import { pick } from '../../core/dialogs';
import { tr } from '../../core/language';
import { putHtml } from '../../writing/assistant';
import { useReplies } from '../replies';

/** While writing: a ready-made reply where the cursor is, with its details filled in by the server. */
export function ReplyMenu({
  editor,
  accountId,
  to,
  subject,
  onUsed,
  onError,
}: {
  editor: RefObject<HTMLDivElement | null>;
  accountId: string;
  to: string;
  subject: string;
  onUsed: () => void;
  onError: (e: string) => void;
}) {
  const { data } = useReplies(!!accountId);
  const own = data?.own ?? [];
  const shared = (data?.shared ?? []).filter((r) => r.accounts?.includes(accountId));
  if (!own.length && !shared.length) return null;
  const choose = async () => {
    // Taken now: the question takes the cursor away.
    const s = document.getSelection();
    const at = s?.rangeCount && editor.current?.contains(s.anchorNode) ? s.getRangeAt(0).cloneRange() : null;
    const id = await pick(tr`Quale risposta?`, [
      ...own.map((r) => ({ value: r.id, text: r.name })),
      ...shared.map((r) => ({ value: r.id, text: r.name, note: tr`condivisa§risposta` })),
    ]);
    if (!id) return;
    try {
      const { html } = await api.replyText(id, { accountId, to, subject });
      if (!editor.current) return;
      const last = putHtml(editor.current, html, at);
      editor.current.focus();
      if (last) document.getSelection()?.collapse(last, last.childNodes.length);
      onUsed();
    } catch (err) {
      onError((err as Error).message);
    }
  };
  return (
    <button type="button" className="icon-btn" title={tr`Risposte pronte`} onClick={() => void choose()}>
      <MessageSquareText size={17} />
    </button>
  );
}
