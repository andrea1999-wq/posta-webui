import { createElement, Fragment } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { ServerOauth } from '../../shared/types';
import { passi } from '../src/components/ServerSignIns';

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
});
