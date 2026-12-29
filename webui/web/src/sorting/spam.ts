import type { AccountFolders, MessageAction } from '../../../shared/types';

/** "Spam" and "Not spam" are moves: the server learns from them. Null if the mailbox has no Spam folder. */
export function azioneSpam(account: AccountFolders | undefined, cartella: string): { spam: boolean; action: MessageAction } | null {
  const uso = (path: string) => account?.folders.find((f) => f.path === path)?.specialUse;
  const verso = (u: 'junk' | 'inbox') => account?.folders.find((f) => f.specialUse === u && f.selectable)?.path;
  const qui = uso(cartella);
  if (qui === 'sent' || qui === 'drafts') return null;
  const spam = qui !== 'junk';
  const destination = verso(spam ? 'junk' : 'inbox');
  return destination ? { spam, action: { type: 'move', destination } } : null;
}
