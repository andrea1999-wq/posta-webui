import { createElement, Fragment } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { ServerOauth } from '../../shared/types';
import { CalendarsNotice, DriveNotice, steps } from '../src/settings/components/ServerSignIns';
import { SiteAccess } from '../src/mailboxes/components/SiteSignIn';

/** The guide shown in the settings, with the names one reads on the other site. */
const guide = (provider: ServerOauth['provider']) =>
  steps({ provider, redirect: `https://posta.example.com/auth/${provider}/ritorno`, clientId: null, fixed: false }).map(
    (p) => renderToStaticMarkup(createElement(Fragment, null, p)),
  );

describe('guida per gli accessi del server', () => {
  it('Microsoft: tre passi, e il modulo campo per campo', () => {
    const p = guide('microsoft');
    expect(p).toHaveLength(3);
    const fields = [...p[1]!.matchAll(/<dt>(.*?)<\/dt><dd>(.*?)<\/dd>/g)].map((m) => m[2]!);
    expect(fields).toHaveLength(4);
    expect(fields[0]).toBe('Posta');
    // Public client: under "Web" Microsoft would ask for a secret Posta doesn't have (AADSTS7000218).
    expect(fields[2]).toMatch(/nativ/);
    expect(fields[3]).toContain('<code>https://posta.example.com/auth/microsoft/ritorno</code>');
  });
  it('Google: resta con il suo indirizzo da copiare', () => {
    expect(guide('google').join('')).toContain('<code>https://posta.example.com/auth/google/ritorno</code>');
  });
  it('avvisa che Google dirà «non verificata» o «non sicura», per la posta e per i calendari, e Microsoft no', () => {
    const p = (who: ServerOauth['provider'], calendars = false) =>
      renderToStaticMarkup(
        createElement(SiteAccess, { who, email: '', displayName: '', color: '', calendars, onDone: () => {} }),
      );
    for (const h of [p('google'), p('google', true)]) {
      expect(h).toContain('non è verificata o non è sicura');
      expect(h.indexOf('«Avanzate»')).toBeLessThan(h.indexOf('«Apri Posta (non sicura)»'));
    }
    expect(p('microsoft')).not.toContain('«Avanzate»');
    // A page can't open a private window: it gives the address for one.
    for (const h of [p('google'), p('microsoft'), p('google', true)])
      expect(h).toContain('Copia il link per una finestra privata');
  });
  it('Google Drive: dice che cosa manca, e sparisce quando è tutto a posto', () => {
    const notice = (state: Parameters<typeof DriveNotice>[0]['state']) =>
      renderToStaticMarkup(
        createElement(DriveNotice, { state, clientId: '123-abc.apps.googleusercontent.com', action: 'PULSANTE' }),
      );
    for (const x of ['off', 'missing'] as const)
      expect(notice(x)).toContain('library/drive.googleapis.com?project=123"');
    expect(notice('missing')).toContain('PULSANTE');
    expect(notice('off')).toContain('Ricontrolla</button>');
    expect(notice('off')).not.toContain('PULSANTE');
    for (const x of ['ok', 'unknown', undefined] as const) expect(notice(x)).toBe('');
    expect(guide('google').join('')).toContain('library/drive.googleapis.com');
  });
  it('Google acceso: ricorda i calendari finché non se ne collega uno di Google', () => {
    const notice = (calendars: Parameters<typeof CalendarsNotice>[0]['calendars']) =>
      renderToStaticMarkup(createElement(CalendarsNotice, { calendars }));
    for (const l of [[], [{ kind: 'ics' as const }]]) {
      expect(notice(l)).toContain('library/calendar-json.googleapis.com');
      expect(notice(l)).toContain('library/caldav.googleapis.com');
    }
    // Google's ID starts with the project number: the links open that one.
    const including = (clientId: string) =>
      renderToStaticMarkup(createElement(CalendarsNotice, { calendars: [], clientId, action: 'PULSANTE' }));
    for (const x of ['calendar-json', 'caldav'])
      expect(including('123-abc.apps.googleusercontent.com')).toContain(`library/${x}.googleapis.com?project=123"`);
    expect(including('123-abc.apps.googleusercontent.com')).toContain('PULSANTE');
    expect(including('strano')).not.toContain('?project=');
    expect(notice([{ kind: 'ics' }, { kind: 'google' }])).toBe('');
    // Not known yet: better nothing than a warning that goes away right after.
    expect(notice(undefined)).toBe('');
  });
});
