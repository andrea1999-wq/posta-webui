import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { MailboxColor } from '../src/mailboxes/components/AccountColor';
import { ACCOUNT_COLORS, SIMILAR_COLORS, colorDistance, suggestColor } from '../src/core/util';

describe('colore delle caselle', () => {
  it('le tonalità proposte si distinguono fra loro', () => {
    expect(new Set(ACCOUNT_COLORS).size).toBe(24);
    for (const [i, a] of ACCOUNT_COLORS.entries())
      for (const b of ACCOUNT_COLORS.slice(i + 1))
        expect(colorDistance(a, b), `${a} ${b}`).toBeGreaterThan(SIMILAR_COLORS / 2);
  });
  it('a una casella nuova ne suggerisce una diversa dalle altre, anche se scelte a mano', () => {
    expect(suggestColor([])).toBe(ACCOUNT_COLORS[0]);
    const used = ['#3a80f4', 'boh'];
    for (let n = 0; n < 7; n++) {
      const c = suggestColor(used);
      for (const u of used.filter((x) => x !== 'boh'))
        expect(colorDistance(c, u), `${c} ${u}`).toBeGreaterThan(SIMILAR_COLORS);
      used.push(c);
    }
  });
  it('quelle degli altri le segnala ma si possono scegliere', () => {
    const html = (value: string) =>
      renderToStaticMarkup(
        createElement(MailboxColor, {
          value,
          otherAccounts: [{ name: 'Lavoro', color: '#3b82f6' }],
          onChange: () => {},
        }),
      );
    expect(html('#3b82f6')).toContain('Somiglia al colore di Lavoro');
    expect(html('#3b82f6')).not.toContain('disabled');
    expect(html('#ef4444')).not.toContain('Somiglia');
    expect(html('#ef4444')).toContain('title="Già di Lavoro"');
  });
});
