import { expect, it } from 'vitest';
import { FORNITORI } from '../src/accountForm';
import { SERVIZI } from '../src/calendario';
import { logoDi } from '../src/components/Logo';

it('ogni servizio di posta ha il suo logo', () => {
  expect(FORNITORI.filter((f) => !logoDi(f.id)).map((f) => f.id)).toEqual([]);
});

it('ogni calendario ha il suo logo, tranne gli indirizzi generici', () => {
  expect(SERVIZI.filter((s) => !logoDi(s.id)).map((s) => s.id)).toEqual(['caldav', 'ics']);
});
