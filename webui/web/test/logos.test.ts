import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it } from 'vitest';
import { PROVIDERS } from '../src/mailboxes/accountForm';
import { SERVICES } from '../src/calendar/services';
import type { AccountView } from '../../shared/types';
import { LogoMono, logoOf, monoOf, serviceOf } from '../src/mailboxes/components/Logo';

it('ogni servizio di posta ha il suo logo', () => {
  expect(PROVIDERS.filter((f) => !logoOf(f.id)).map((f) => f.id)).toEqual([]);
});

it('ogni calendario ha il suo logo, tranne gli indirizzi generici', () => {
  expect(SERVICES.filter((s) => !logoOf(s.id)).map((s) => s.id)).toEqual(['caldav', 'ics']);
});

it('ogni servizio di posta ha anche il marchio a un colore, che prende quello del tema', () => {
  expect(PROVIDERS.filter((f) => !monoOf(f.id)).map((f) => f.id)).toEqual([]);
  expect(renderToStaticMarkup(createElement(LogoMono, { account: { email: 'a@gmail.com' } as AccountView }))).toContain(
    'fill="currentColor"',
  );
});

it('il servizio si riconosce dall’indirizzo o, con un dominio proprio, dal server', () => {
  const of = (email: string, host: string) => serviceOf({ email, imap: { host } } as AccountView)?.id;
  expect(of('a@libero.it', 'altro.it')).toBe('libero');
  expect(of('a@mio.it', 'imaps.aruba.it')).toBe('aruba');
  expect(of('a@mio.it', 'outlook.office365.com')).toBe('m365');
  expect(of('a@mio.it', 'mail.mio.it')).toBeUndefined();
});
