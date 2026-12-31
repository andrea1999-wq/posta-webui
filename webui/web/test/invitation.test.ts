import { describe, expect, it } from 'vitest';
import { inviteCode } from '../src/sign-in/invitation';

describe('invito di chi gestisce il server', () => {
  it('prende solo un codice vero', () => {
    const c = 'aB3_-'.repeat(8) + 'xyz';
    expect(inviteCode(`#invito=${c}`)).toBe(c);
    for (const x of [
      '',
      '#',
      '#invito=',
      `#invito=${c}x`,
      `#invito=${c.slice(1)}`,
      `#altro=${c}`,
      `?invito=${c}`,
      '#invito=<script>',
    ])
      expect(inviteCode(x), x).toBeNull();
  });
});
