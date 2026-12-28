import { describe, expect, it } from 'vitest';
import { conAccessi, conFornitore, conServer, fornitoreDelServer, fornitoreDi, FORNITORI, indirizzoIntero, newAccountInput, idMicrosoft, leggiGoogle, mancanti } from '../src/mailboxes/accountForm';

const server = (port: number) => ({ host: '', port, tls: 'tls' as const, user: '' });
const defaults = { name: '', displayName: '', email: '', imap: server(993), smtp: server(465), password: false };
const vuota = (email = '') => ({ ...newAccountInput([], defaults), email });

describe('nuova casella', () => {
  it('parte senza password e con la cifratura accesa', () => {
    const v = vuota();
    expect([v.imap.password, v.smtp.password, v.imap.tls, v.smtp.tls]).toEqual(['', '', 'tls', 'tls']);
  });

  it('riconosce il servizio dal dominio esatto, non da uno che gli somiglia', () => {
    for (const [e, id] of [['Anna@GMAIL.com', 'gmail'], ['anna@icloud.com', 'icloud'], ['anna@hotmail.it', 'outlook'], ['anna@ik.me', 'infomaniak'], ['anna@web.de', 'webde'], ['anna@yahoo.it', 'yahoo'], ['anna@yahoo.com.br', 'yahoo'], ['anna@yahoo.co.in', 'yahoo']]) expect(fornitoreDi(e!)?.id).toBe(id);
    for (const e of ['anna@gmail.com.example.org', 'anna@notgmail.com', 'anna@yahoo.co.jp', 'anna', 'anna@', '']) expect(fornitoreDi(e)).toBeNull();
  });

  it('ogni servizio è scritto bene: un solo id e dominio, sempre cifrato, o un modo per entrare o il motivo per cui non si può', () => {
    const ids = FORNITORI.map((f) => f.id);
    const domini = FORNITORI.flatMap((f) => f.domini);
    expect(new Set(ids).size).toBe(ids.length);
    expect(new Set(domini).size).toBe(domini.length);
    for (const f of FORNITORI) {
      for (const s of [f.imap, f.smtp]) expect(s?.tls, f.id).not.toBe('none');
      expect(!!f.imap, f.id).toBe(!!f.smtp);
      // Either one signs in (on the site, with the password or both ways) or we say why not.
      expect(!!(f.imap || f.oauth), f.id).toBe(!f.chiuso);
      if (f.link) expect(f.link).toMatch(/^https:\/\//);
    }
    expect(FORNITORI.find((f) => f.id === 'gmail')!.appendSent).toBe(false);
    expect(FORNITORI.filter((f) => f.oauth).map((f) => [f.id, f.oauth])).toEqual([['gmail', 'google'], ['outlook', 'microsoft'], ['m365', 'microsoft']]);
  });

  it("senza l'accesso dal sito Gmail resta con la password e Outlook dice perché non si può", () => {
    const con = (id: string, a: ('google' | 'microsoft')[]) => conAccessi(FORNITORI.find((f) => f.id === id)!, a);
    expect(con('gmail', ['google']).oauth).toBe('google');
    expect(con('gmail', ['microsoft'])).toMatchObject({ principale: true, perApp: true, imap: { host: 'imap.gmail.com' } });
    expect([con('gmail', []).oauth, con('gmail', []).chiuso]).toEqual([undefined, undefined]);
    for (const id of ['outlook', 'm365']) {
      expect(con(id, ['microsoft'])).toBe(FORNITORI.find((f) => f.id === id));
      expect(con(id, ['google'])).toMatchObject({ principale: true, chiuso: expect.stringContaining('sito di Microsoft') });
    }
    expect(con('libero', [])).toBe(FORNITORI.find((f) => f.id === 'libero'));
  });

  it('dice quali accessi mancano e riconosce un ID di Microsoft', () => {
    expect([mancanti([]), mancanti(['google']), mancanti(['google', 'microsoft'])]).toEqual([['google', 'microsoft'], ['microsoft'], []]);
    expect(idMicrosoft(' AAAAAAAA-2222-3333-4444-555555555555 ')).toBe(true);
    for (const x of ['', 'aaaaaaaa-2222-3333-4444', 'gggggggg-2222-3333-4444-555555555555', 'AAAAAAAA-2222-3333-4444-555555555555x']) expect(idMicrosoft(x), x).toBe(false);
  });

  it('legge il file di Google e si accorge se è quello sbagliato', () => {
    const qui = 'https://posta.example.com/auth/google/ritorno';
    const file = (web: object) => JSON.stringify({ web: { client_id: 'a.apps.googleusercontent.com', client_secret: 's', redirect_uris: [qui], ...web } });
    expect(leggiGoogle(file({}), qui)).toEqual({ id: 'a.apps.googleusercontent.com', segreto: 's' });
    for (const x of ['', 'null', '[]', '{"installed":{"client_id":"a","client_secret":"b"}}', file({ client_secret: undefined })]) expect(leggiGoogle(x, qui), x).toEqual({ errore: expect.stringContaining('Applicazione web') });
    for (const redirect_uris of [undefined, ['https://altro.example.com/auth/google/ritorno']]) expect(leggiGoogle(file({ redirect_uris }), qui)).toEqual({ errore: expect.stringContaining(qui) });
  });

  it('usa i server trovati, con il loro nome utente, senza portarsi dietro la password di un altro servizio', () => {
    const s = (host: string, port: number) => ({ host, port, tls: 'tls' as const, user: 'anna' });
    const v = vuota('anna@x.it');
    const a = conServer({ ...v, imap: { ...v.imap, password: 'segreta' } }, s('mail.x.it', 993), s('mail.x.it', 465), true);
    expect([a.imap.host, a.imap.user, a.imap.password]).toEqual(['mail.x.it', 'anna', 'segreta']);
    expect(conServer(a, s('mail.altro.it', 993), s('mail.altro.it', 465), true).imap.password).toBe('');
  });

  it('mette il nome utente come lo vuole il servizio', () => {
    expect(conFornitore(vuota('anna@web.de'), fornitoreDi('anna@web.de')!).imap).toMatchObject({ host: 'imap.web.de', user: 'anna' });
    expect(conFornitore(vuota('anna@libero.it'), fornitoreDi('anna@libero.it')!).smtp).toMatchObject({ host: 'smtp.libero.it', user: 'anna@libero.it' });
  });

  it('riconosce Microsoft, Gmail e OVH dietro un dominio proprio', () => {
    expect(['outlook.office365.com', 'imap.gmail.com', 'SSL0.ovh.net'].map((h) => fornitoreDelServer(h)?.id)).toEqual(['m365', 'gmail', 'ovh']);
    expect(['mail.finto-outlook.com', 'outlook.com.example.org', ''].map(fornitoreDelServer)).toEqual([null, null, null]);
  });

  it('cerca solo con un indirizzo finito', () => {
    expect(['anna', 'anna@x', 'anna@x.', 'anna@x.i', 'anna@x.it', ' anna@posta.x.it '].map(indirizzoIntero)).toEqual([false, false, false, false, true, true]);
  });
});
