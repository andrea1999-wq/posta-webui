import { describe, expect, it } from 'vitest';
import type { AccountFolders, FolderView, SpecialUse } from '../../shared/types';
import { spamAction } from '../src/sorting/spam';

const f = (path: string, specialUse: SpecialUse | null): FolderView => ({
  path,
  name: path,
  delimiter: '/',
  parentPath: '',
  specialUse,
  selectable: true,
  unread: 0,
  total: 0,
});
const mailbox: AccountFolders = {
  accountId: 'a',
  folders: [f('INBOX', 'inbox'), f('Junk', 'junk'), f('Sent', 'sent'), f('Lavoro', null)],
};

describe('spam', () => {
  it('manda in Spam da ogni cartella e riporta in arrivo da Spam', () => {
    expect(spamAction(mailbox, 'INBOX')).toEqual({ spam: true, action: { type: 'move', destination: 'Junk' } });
    expect(spamAction(mailbox, 'Lavoro')?.spam).toBe(true);
    expect(spamAction(mailbox, 'Junk')).toEqual({ spam: false, action: { type: 'move', destination: 'INBOX' } });
  });
  it('non si propone per ciò che hai scritto tu, né senza una cartella Spam', () => {
    expect(spamAction(mailbox, 'Sent')).toBeNull();
    expect(spamAction({ ...mailbox, folders: [f('INBOX', 'inbox')] }, 'INBOX')).toBeNull();
    expect(spamAction(undefined, 'INBOX')).toBeNull();
  });
});
