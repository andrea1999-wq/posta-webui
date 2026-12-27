import { expect, it } from 'vitest';
import { accessiInVista } from '../src/components/SettingsDialog';

it('la scheda Accessi si vede solo se c\'è qualcosa da sistemare, e non sparisce mentre la si usa', () => {
  expect(accessiInVista(true, false, false)).toBe(false);
  expect(accessiInVista(true, true, false)).toBe(true);
  expect(accessiInVista(true, false, true)).toBe(true);
  expect(accessiInVista(false, true, true)).toBe(false);
});
