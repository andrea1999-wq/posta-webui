import { describe, expect, it } from 'vitest';
import type { AccountFolders, FolderView, SpecialUse } from '../../shared/types';
import { azioneSpam } from '../src/sorting/spam';

const f = (path: string, specialUse: SpecialUse | null): FolderView => ({ path, name: path, delimiter: '/', parentPath: '', specialUse, selectable: true, unread: 0, total: 0 });
const casella: AccountFolders = { accountId: 'a', folders: [f('INBOX', 'inbox'), f('Junk', 'junk'), f('Sent', 'sent'), f('Lavoro', null)] };

describe('spam', () => {
  it('manda in Spam da ogni cartella e riporta in arrivo da Spam', () => {
    expect(azioneSpam(casella, 'INBOX')).toEqual({ spam: true, action: { type: 'move', destination: 'Junk' } });
    expect(azioneSpam(casella, 'Lavoro')?.spam).toBe(true);
    expect(azioneSpam(casella, 'Junk')).toEqual({ spam: false, action: { type: 'move', destination: 'INBOX' } });
  });
  it('non si propone per ciò che hai scritto tu, né senza una cartella Spam', () => {
    expect(azioneSpam(casella, 'Sent')).toBeNull();
    expect(azioneSpam({ ...casella, folders: [f('INBOX', 'inbox')] }, 'INBOX')).toBeNull();
    expect(azioneSpam(undefined, 'INBOX')).toBeNull();
  });
});
