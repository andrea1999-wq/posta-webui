import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it } from 'vitest';
import { FORNITORI } from '../src/mailboxes/accountForm';
import { SERVIZI } from '../src/calendar/services';
import type { AccountView } from '../../shared/types';
import { LogoMono, logoDi, monoDi, servizioDi } from '../src/mailboxes/components/Logo';

it('ogni servizio di posta ha il suo logo', () => {
  expect(FORNITORI.filter((f) => !logoDi(f.id)).map((f) => f.id)).toEqual([]);
});

it('ogni calendario ha il suo logo, tranne gli indirizzi generici', () => {
  expect(SERVIZI.filter((s) => !logoDi(s.id)).map((s) => s.id)).toEqual(['caldav', 'ics']);
});

it('ogni servizio di posta ha anche il marchio a un colore, che prende quello del tema', () => {
  expect(FORNITORI.filter((f) => !monoDi(f.id)).map((f) => f.id)).toEqual([]);
  expect(renderToStaticMarkup(createElement(LogoMono, { account: { email: 'a@gmail.com' } as AccountView }))).toContain('fill="currentColor"');
});

it('il servizio si riconosce dall’indirizzo o, con un dominio proprio, dal server', () => {
  const di = (email: string, host: string) => servizioDi({ email, imap: { host } } as AccountView)?.id;
  expect(di('a@libero.it', 'altro.it')).toBe('libero');
  expect(di('a@mio.it', 'imaps.aruba.it')).toBe('aruba');
  expect(di('a@mio.it', 'outlook.office365.com')).toBe('m365');
  expect(di('a@mio.it', 'mail.mio.it')).toBeUndefined();
});
