import { createElement, Fragment } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { ServerOauth } from '../../shared/types';
import { AvvisoCalendari, AvvisoDrive, passi } from '../src/settings/components/ServerSignIns';
import { AccessoSito } from '../src/mailboxes/components/SiteSignIn';

/** The guide shown in the settings, with the names one reads on the other site. */
const guida = (provider: ServerOauth['provider']) =>
  passi({ provider, redirect: `https://posta.example.com/auth/${provider}/ritorno`, clientId: null, fixed: false }).map((p) => renderToStaticMarkup(createElement(Fragment, null, p)));

describe('guida per gli accessi del server', () => {
  it('Microsoft: tre passi, e il modulo campo per campo', () => {
    const p = guida('microsoft');
    expect(p).toHaveLength(3);
    const campi = [...p[1]!.matchAll(/<dt>(.*?)<\/dt><dd>(.*?)<\/dd>/g)].map((m) => m[2]!);
    expect(campi).toHaveLength(4);
    expect(campi[0]).toBe('Posta');
    // Public client: under "Web" Microsoft would ask for a secret Posta doesn't have (AADSTS7000218).
    expect(campi[2]).toMatch(/nativ/);
    expect(campi[3]).toContain('<code>https://posta.example.com/auth/microsoft/ritorno</code>');
  });
  it('Google: resta con il suo indirizzo da copiare', () => {
    expect(guida('google').join('')).toContain('<code>https://posta.example.com/auth/google/ritorno</code>');
  });
  it('avvisa che Google dirà «non verificata» o «non sicura», per la posta e per i calendari, e Microsoft no', () => {
    const p = (chi: ServerOauth['provider'], calendari = false) => renderToStaticMarkup(createElement(AccessoSito, { chi, email: '', displayName: '', color: '', calendari, onDone: () => {} }));
    for (const h of [p('google'), p('google', true)]) {
      expect(h).toContain('non è verificata o non è sicura');
      expect(h.indexOf('«Avanzate»')).toBeLessThan(h.indexOf('«Apri Posta (non sicura)»'));
    }
    expect(p('microsoft')).not.toContain('«Avanzate»');
    // A page can't open a private window: it gives the address for one.
    for (const h of [p('google'), p('microsoft'), p('google', true)]) expect(h).toContain('Copia il link per una finestra privata');
  });
  it('Google Drive: dice che cosa manca, e sparisce quando è tutto a posto', () => {
    const avviso = (stato: Parameters<typeof AvvisoDrive>[0]['stato']) => renderToStaticMarkup(createElement(AvvisoDrive, { stato, clientId: '123-abc.apps.googleusercontent.com', azione: 'PULSANTE' }));
    for (const x of ['off', 'missing'] as const) expect(avviso(x)).toContain('library/drive.googleapis.com?project=123"');
    expect(avviso('missing')).toContain('PULSANTE');
    expect(avviso('off')).toContain('Ricontrolla</button>');
    expect(avviso('off')).not.toContain('PULSANTE');
    for (const x of ['ok', 'unknown', undefined] as const) expect(avviso(x)).toBe('');
    expect(guida('google').join('')).toContain('library/drive.googleapis.com');
  });
  it('Google acceso: ricorda i calendari finché non se ne collega uno di Google', () => {
    const avviso = (calendari: Parameters<typeof AvvisoCalendari>[0]['calendari']) => renderToStaticMarkup(createElement(AvvisoCalendari, { calendari }));
    for (const l of [[], [{ kind: 'ics' as const }]]) {
      expect(avviso(l)).toContain('library/calendar-json.googleapis.com');
      expect(avviso(l)).toContain('library/caldav.googleapis.com');
    }
    // Google's ID starts with the project number: the links open that one.
    const con = (clientId: string) => renderToStaticMarkup(createElement(AvvisoCalendari, { calendari: [], clientId, azione: 'PULSANTE' }));
    for (const x of ['calendar-json', 'caldav']) expect(con('123-abc.apps.googleusercontent.com')).toContain(`library/${x}.googleapis.com?project=123"`);
    expect(con('123-abc.apps.googleusercontent.com')).toContain('PULSANTE');
    expect(con('strano')).not.toContain('?project=');
    expect(avviso([{ kind: 'ics' }, { kind: 'google' }])).toBe('');
    // Not known yet: better nothing than a warning that goes away right after.
    expect(avviso(undefined)).toBe('');
  });
});
