import type { AccountFolders, MessageAction } from '../../shared/types';

/** "È spam" o "Non è spam" sono spostamenti: il server impara da quelli. Null se la casella non ha una cartella Spam. */
export function azioneSpam(account: AccountFolders | undefined, cartella: string): { spam: boolean; action: MessageAction } | null {
  const uso = (path: string) => account?.folders.find((f) => f.path === path)?.specialUse;
  const verso = (u: 'junk' | 'inbox') => account?.folders.find((f) => f.specialUse === u && f.selectable)?.path;
  const qui = uso(cartella);
  if (qui === 'sent' || qui === 'drafts') return null;
  const spam = qui !== 'junk';
  const destination = verso(spam ? 'junk' : 'inbox');
  return destination ? { spam, action: { type: 'move', destination } } : null;
}
