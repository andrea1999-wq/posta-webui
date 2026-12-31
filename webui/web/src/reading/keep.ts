import type { QueryClient } from '@tanstack/react-query';

const MOST = 8;
/** Messages read a while ago leave the memory: with the pictures inside one can take many MB, and the server gives it back at once. */
export function forgetOldMessages(qc: QueryClient, most = MOST) {
  const cache = qc.getQueryCache();
  const closed = cache
    .findAll({ queryKey: ['message'], type: 'inactive' })
    .sort((a, b) => b.state.dataUpdatedAt - a.state.dataUpdatedAt);
  for (const q of closed.slice(most)) cache.remove(q);
}
