import { describe, expect, it } from 'vitest';
import { closesDownward, towardsBottom } from '../src/appearance/sheets';

describe('riquadri da trascinare giù', () => {
  it('si prendono solo andando verso il basso', () => {
    expect(towardsBottom(2, 3)).toBeNull();
    expect(towardsBottom(3, 20)).toBe(true);
    expect(towardsBottom(20, 20)).toBe(false);
    expect(towardsBottom(0, -20)).toBe(false);
  });
  it('si chiudono se si va abbastanza giù o in fretta, altrimenti tornano su', () => {
    expect(closesDownward(100, 700, 0)).toBe(false);
    expect(closesDownward(230, 700, 0)).toBe(true);
    expect(closesDownward(270, 2000, 0)).toBe(true);
    expect(closesDownward(40, 700, 1)).toBe(true);
    expect(closesDownward(10, 700, 3)).toBe(false);
    // Far, but going back up.
    expect(closesDownward(400, 700, -1)).toBe(false);
  });
});
