import { describe, expect, it } from 'vitest';
import {
  withSignIns,
  withProvider,
  withServer,
  providerOfServer,
  providerOf,
  PROVIDERS,
  fullAddress,
  newAccountInput,
  idMicrosoft,
  readGoogle,
  missing,
} from '../src/mailboxes/accountForm';

const server = (port: number) => ({ host: '', port, tls: 'tls' as const, user: '' });
const defaults = { name: '', displayName: '', email: '', imap: server(993), smtp: server(465), password: false };
const empty = (email = '') => ({ ...newAccountInput([], defaults), email });

describe('nuova casella', () => {
  it('parte senza password e con la cifratura accesa', () => {
    const v = empty();
    expect([v.imap.password, v.smtp.password, v.imap.tls, v.smtp.tls]).toEqual(['', '', 'tls', 'tls']);
  });

  it('riconosce il servizio dal dominio esatto, non da uno che gli somiglia', () => {
    for (const [e, id] of [
      ['Anna@GMAIL.com', 'gmail'],
      ['anna@icloud.com', 'icloud'],
      ['anna@hotmail.it', 'outlook'],
      ['anna@ik.me', 'infomaniak'],
      ['anna@web.de', 'webde'],
      ['anna@yahoo.it', 'yahoo'],
      ['anna@yahoo.com.br', 'yahoo'],
      ['anna@yahoo.co.in', 'yahoo'],
      ['anna@postecert.it', 'postecert'],
      ['anna@postecertifica.it', 'postecertifica'],
    ])
      expect(providerOf(e!)?.id).toBe(id);
    for (const e of ['anna@gmail.com.example.org', 'anna@notgmail.com', 'anna@yahoo.co.jp', 'anna', 'anna@', ''])
      expect(providerOf(e)).toBeNull();
  });

  it('ogni servizio è scritto bene: un solo id e dominio, sempre cifrato, o un modo per entrare o il motivo per cui non si può', () => {
    const ids = PROVIDERS.map((f) => f.id);
    const domains = PROVIDERS.flatMap((f) => f.domains);
    expect(new Set(ids).size).toBe(ids.length);
    expect(new Set(domains).size).toBe(domains.length);
    for (const f of PROVIDERS) {
      for (const s of [f.imap, f.smtp]) expect(s?.tls, f.id).not.toBe('none');
      expect(!!f.imap, f.id).toBe(!!f.smtp);
      // Either one signs in (on the site, with the password or both ways) or we say why not.
      expect(!!(f.imap || f.oauth), f.id).toBe(!f.closed);
      if (f.link) expect(f.link).toMatch(/^https:\/\//);
    }
    // Poste's two certified mail domains have a server each, and both want a password made on purpose.
    for (const d of ['postecert.it', 'postecertifica.it']) {
      const f = providerOf(`anna@${d}`)!;
      expect([f.imap, f.smtp]).toEqual([
        { host: `mail.${d}`, port: 993, tls: 'tls' },
        { host: `mail.${d}`, port: 465, tls: 'tls' },
      ]);
      expect(f.note).toContain('password per client');
      expect(providerOfServer(`mail.${d}`)).toBe(f);
    }
    expect(PROVIDERS.find((f) => f.id === 'gmail')!.appendSent).toBe(false);
    expect(PROVIDERS.filter((f) => f.oauth).map((f) => [f.id, f.oauth])).toEqual([
      ['gmail', 'google'],
      ['outlook', 'microsoft'],
      ['m365', 'microsoft'],
    ]);
  });

  it("senza l'accesso dal sito Gmail resta con la password e Outlook dice perché non si può", () => {
    const including = (id: string, a: ('google' | 'microsoft')[]) =>
      withSignIns(
        PROVIDERS.find((f) => f.id === id)!,
        a,
      );
    expect(including('gmail', ['google']).oauth).toBe('google');
    expect(including('gmail', ['microsoft'])).toMatchObject({
      primary: true,
      forApp: true,
      imap: { host: 'imap.gmail.com' },
    });
    expect([including('gmail', []).oauth, including('gmail', []).closed]).toEqual([undefined, undefined]);
    for (const id of ['outlook', 'm365']) {
      expect(including(id, ['microsoft'])).toBe(PROVIDERS.find((f) => f.id === id));
      expect(including(id, ['google'])).toMatchObject({
        primary: true,
        closed: expect.stringContaining('sito di Microsoft'),
      });
    }
    expect(including('libero', [])).toBe(PROVIDERS.find((f) => f.id === 'libero'));
  });

  it('dice quali accessi mancano e riconosce un ID di Microsoft', () => {
    expect([missing([]), missing(['google']), missing(['google', 'microsoft'])]).toEqual([
      ['google', 'microsoft'],
      ['microsoft'],
      [],
    ]);
    expect(idMicrosoft(' AAAAAAAA-2222-3333-4444-555555555555 ')).toBe(true);
    for (const x of [
      '',
      'aaaaaaaa-2222-3333-4444',
      'gggggggg-2222-3333-4444-555555555555',
      'AAAAAAAA-2222-3333-4444-555555555555x',
    ])
      expect(idMicrosoft(x), x).toBe(false);
  });

  it('legge il file di Google e si accorge se è quello sbagliato', () => {
    const here = 'https://posta.example.com/auth/google/ritorno';
    const file = (web: object) =>
      JSON.stringify({
        web: { client_id: 'a.apps.googleusercontent.com', client_secret: 's', redirect_uris: [here], ...web },
      });
    expect(readGoogle(file({}), here)).toEqual({ id: 'a.apps.googleusercontent.com', secret: 's' });
    for (const x of [
      '',
      'null',
      '[]',
      '{"installed":{"client_id":"a","client_secret":"b"}}',
      file({ client_secret: undefined }),
    ])
      expect(readGoogle(x, here), x).toEqual({ error: expect.stringContaining('Applicazione web') });
    for (const redirect_uris of [undefined, ['https://altro.example.com/auth/google/ritorno']])
      expect(readGoogle(file({ redirect_uris }), here)).toEqual({ error: expect.stringContaining(here) });
  });

  it('usa i server trovati, con il loro nome utente, senza portarsi dietro la password di un altro servizio', () => {
    const s = (host: string, port: number) => ({ host, port, tls: 'tls' as const, user: 'anna' });
    const v = empty('anna@x.it');
    const a = withServer(
      { ...v, imap: { ...v.imap, password: 'segreta' } },
      s('mail.x.it', 993),
      s('mail.x.it', 465),
      true,
    );
    expect([a.imap.host, a.imap.user, a.imap.password]).toEqual(['mail.x.it', 'anna', 'segreta']);
    expect(withServer(a, s('mail.altro.it', 993), s('mail.altro.it', 465), true).imap.password).toBe('');
  });

  it('mette il nome utente come lo vuole il servizio', () => {
    expect(withProvider(empty('anna@web.de'), providerOf('anna@web.de')!).imap).toMatchObject({
      host: 'imap.web.de',
      user: 'anna',
    });
    expect(withProvider(empty('anna@libero.it'), providerOf('anna@libero.it')!).smtp).toMatchObject({
      host: 'smtp.libero.it',
      user: 'anna@libero.it',
    });
  });

  it('riconosce Microsoft, Gmail e OVH dietro un dominio proprio', () => {
    expect(['outlook.office365.com', 'imap.gmail.com', 'SSL0.ovh.net'].map((h) => providerOfServer(h)?.id)).toEqual([
      'm365',
      'gmail',
      'ovh',
    ]);
    expect(['mail.finto-outlook.com', 'outlook.com.example.org', ''].map(providerOfServer)).toEqual([null, null, null]);
  });

  it('cerca solo con un indirizzo finito', () => {
    expect(['anna', 'anna@x', 'anna@x.', 'anna@x.i', 'anna@x.it', ' anna@posta.x.it '].map(fullAddress)).toEqual([
      false,
      false,
      false,
      false,
      true,
      true,
    ]);
  });
});
