import { describe, expect, it } from 'vitest';
import { separateRecipients as s } from '../src/recipients';

describe('separateRecipients', () => {
  it.each([
    ['anna@example.com ', 'anna@example.com, '],
    ['anna@example.com luca@example.com', 'anna@example.com, luca@example.com'],
    ['a@example.com\n b@example.com;c@example.com', 'a@example.com, b@example.com,c@example.com'],
    ['Mario Rossi <m@example.com> l@example.com', 'Mario Rossi <m@example.com>, l@example.com'],
  ])('%j → %j', (da, a) => {
    expect(s(da)).toBe(a);
    expect(s(a)).toBe(a);
  });
  it.each(['Mario Ro', 'anna@exam', 'anna@example ', 'a@example.com, ', 'a@example.com <a@example.com>', '"Rossi; Mario a@example.com x" <m@example.com>', 'a@example.com , b'])('leaves %j as it is', (x) => expect(s(x)).toBe(x));
});
