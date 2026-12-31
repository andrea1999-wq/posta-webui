import type { ListResponse, MessageSummary } from './types.js';

/**
 * Messages of the loaded pages, in the order to show them. Pages normally just follow each other; after
 * one that left slow mailboxes behind (`pending`), what those send later belongs further up. Each
 * mailbox keeps its own order (highest UID first), as the server does.
 */
export function mergePages(pages: ListResponse[]): MessageSummary[] {
  const all = pages.flatMap((p) => p.messages);
  if (!pages.some((p) => p.pending?.length)) return all;
  const queues = new Map<string, MessageSummary[]>();
  for (const m of all) {
    const k = `${m.accountId}\0${m.folder}`;
    const q = queues.get(k);
    if (q) q.push(m);
    else queues.set(k, [m]);
  }
  const next = [...queues.values()].map((list) => ({ list, i: 0 }));
  const out: MessageSummary[] = [];
  while (out.length < all.length) {
    let best: (typeof next)[number] | null = null;
    for (const q of next)
      if (q.i < q.list.length && (!best || q.list[q.i]!.arrived > best.list[best.i]!.arrived)) best = q;
    out.push(best!.list[best!.i++]!);
  }
  return out;
}
