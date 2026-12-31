import { describe, expect, it } from 'vitest';
import { whatsNew } from '../src/settings/components/ServerVersion';

describe('le novità di una versione del server', () => {
  const notes =
    'Intro\r\n\r\n- **Users**: more people\r\n- `ghcr.io` image\r\n\r\n---\r\n\r\n- **Utenti**: più persone\r\n';
  it('nella propria lingua, altrimenti in inglese', () => {
    expect(whatsNew(notes, 'it-IT')).toEqual(['Utenti: più persone']);
    for (const l of ['en-GB', 'de-DE'])
      expect(whatsNew(notes, l)).toEqual(['Intro', 'Users: more people', 'ghcr.io image']);
    expect(whatsNew('- Only one', 'it')).toEqual(['Only one']);
    expect(whatsNew('', 'it')).toEqual([]);
  });
});
