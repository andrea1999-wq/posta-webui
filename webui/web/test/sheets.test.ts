import { describe, expect, it } from 'vitest';
import { chiudeGiu, versoGiu } from '../src/appearance/sheets';

describe('riquadri da trascinare giù', () => {
  it('si prendono solo andando verso il basso', () => {
    expect(versoGiu(2, 3)).toBeNull();
    expect(versoGiu(3, 20)).toBe(true);
    expect(versoGiu(20, 20)).toBe(false);
    expect(versoGiu(0, -20)).toBe(false);
  });
  it('si chiudono se si va abbastanza giù o in fretta, altrimenti tornano su', () => {
    expect(chiudeGiu(100, 700, 0)).toBe(false);
    expect(chiudeGiu(230, 700, 0)).toBe(true);
    expect(chiudeGiu(270, 2000, 0)).toBe(true);
    expect(chiudeGiu(40, 700, 1)).toBe(true);
    expect(chiudeGiu(10, 700, 3)).toBe(false);
    // Far, but going back up.
    expect(chiudeGiu(400, 700, -1)).toBe(false);
  });
});
