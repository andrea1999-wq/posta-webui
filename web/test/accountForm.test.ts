import { describe, expect, it } from 'vitest';
import { conFornitore, conServer, fornitoreDelServer, fornitoreDi, FORNITORI, indirizzoIntero, newAccountInput } from '../src/accountForm';

const server = (port: number) => ({ host: '', port, tls: 'tls' as const, user: '' });
const defaults = { name: '', displayName: '', email: '', imap: server(993), smtp: server(465), password: false };
const vuota = (email = '') => ({ ...newAccountInput(0, defaults), email });

describe('nuova casella', () => {
  it('parte senza password e con la cifratura accesa', () => {
    const v = vuota();
    expect([v.imap.password, v.smtp.password, v.imap.tls, v.smtp.tls]).toEqual(['', '', 'tls', 'tls']);
  });

  it('riconosce il servizio dal dominio esatto, non da uno che gli somiglia', () => {
    for (const [e, id] of [['Anna@GMAIL.com', 'gmail'], ['anna@icloud.com', 'icloud'], ['anna@hotmail.it', 'outlook'], ['anna@ik.me', 'infomaniak'], ['anna@web.de', 'webde']]) expect(fornitoreDi(e!)?.id).toBe(id);
    for (const e of ['anna@gmail.com.example.org', 'anna@notgmail.com', 'anna', 'anna@', '']) expect(fornitoreDi(e)).toBeNull();
  });

  it('ogni servizio è scritto bene: un solo id e dominio, sempre cifrato, o un modo per entrare o il motivo per cui non si può', () => {
    const ids = FORNITORI.map((f) => f.id);
    const domini = FORNITORI.flatMap((f) => f.domini);
    expect(new Set(ids).size).toBe(ids.length);
    expect(new Set(domini).size).toBe(domini.length);
    for (const f of FORNITORI) {
      for (const s of [f.imap, f.smtp]) expect(s?.tls, f.id).not.toBe('none');
      expect([!!(f.imap && f.smtp), !!f.microsoft, !!f.chiuso].filter(Boolean), f.id).toHaveLength(1);
      if (f.link) expect(f.link).toMatch(/^https:\/\//);
    }
    expect(FORNITORI.find((f) => f.id === 'gmail')!.appendSent).toBe(false);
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
