import type { AccountFolders, MessageAction } from '../../../shared/types';

/** "Spam" and "Not spam" are moves: the server learns from them. Null if the mailbox has no Spam folder. */
export function spamAction(
  account: AccountFolders | undefined,
  folder: string,
): { spam: boolean; action: MessageAction } | null {
  const usage = (path: string) => account?.folders.find((f) => f.path === path)?.specialUse;
  const folderFor = (u: 'junk' | 'inbox') => account?.folders.find((f) => f.specialUse === u && f.selectable)?.path;
  const here = usage(folder);
  if (here === 'sent' || here === 'drafts') return null;
  const spam = here !== 'junk';
  const destination = folderFor(spam ? 'junk' : 'inbox');
  return destination ? { spam, action: { type: 'move', destination } } : null;
}
