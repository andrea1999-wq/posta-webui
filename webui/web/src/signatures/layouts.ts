import type { SignatureDetails, SignatureStyle } from '../../../shared/types';
import { tr } from '../core/language';
import { escapeHtml } from '../core/util';
import { FONTS } from '../writing/formatting';
import { linkOf } from './social';

export const DETAILS: SignatureDetails = {
  greeting: '',
  name: '',
  role: '',
  company: '',
  phone: '',
  email: '',
  site: '',
  address: '',
};
export const STYLE: SignatureStyle = { layout: 'side', color: '#1c7ed6', font: '', size: 14, photo: 96 };
export const FIELDS: [keyof SignatureDetails, string][] = [
  ['greeting', tr`Saluto`],
  ['name', tr`Nome`],
  ['role', tr`Ruolo`],
  ['company', tr`Azienda`],
  ['phone', tr`Telefono`],
  ['email', tr`Email`],
  ['site', tr`Sito web`],
  ['address', tr`Indirizzo`],
];

interface Parts {
  photo: string;
  name: string;
  /** Role and company. */
  under: string;
  /** Phone, email, site, address: those filled in. */
  contacts: string[];
  color: string;
}
const lines = (l: string[]) =>
  l
    .filter(Boolean)
    .map((x) => `<div>${x}</div>`)
    .join('');
/** Tables, because they are what every mail program lays out the same way. */
const row = (cells: [string, string][]) =>
  `<table style="border-collapse:collapse"><tbody><tr>${cells
    .filter(([, x]) => x)
    .map(([css, x]) => `<td style="${css}">${x}</td>`)
    .join('')}</tr></tbody></table>`;

export const LAYOUTS: Record<string, { name: string; draw: (p: Parts) => string }> = {
  side: {
    name: tr`Foto a sinistra`,
    draw: (p) =>
      row([
        ['padding:0 16px 0 0;vertical-align:top', p.photo],
        ['vertical-align:top', lines([p.name, p.under, ...p.contacts])],
      ]),
  },
  right: {
    name: tr`Foto a destra`,
    draw: (p) =>
      row([
        ['padding:0 16px 0 0;vertical-align:top', lines([p.name, p.under, ...p.contacts])],
        ['vertical-align:top', p.photo],
      ]),
  },
  bar: {
    name: tr`Con una riga colorata`,
    draw: (p) =>
      row([
        ['padding:0 14px 0 0;vertical-align:middle', p.photo],
        [
          `padding:2px 0 2px 14px;border-left:3px solid ${p.color};vertical-align:middle`,
          lines([p.name, p.under, ...p.contacts]),
        ],
      ]),
  },
  columns: {
    name: tr`Due colonne`,
    draw: (p) =>
      row([
        ['padding:0 16px 0 0;vertical-align:middle', p.photo],
        ['padding:0 16px 0 0;vertical-align:middle', lines([p.name, p.under])],
        [`padding:0 0 0 16px;border-left:1px solid ${p.color};vertical-align:middle`, lines(p.contacts)],
      ]),
  },
  center: {
    name: tr`Al centro`,
    draw: (p) =>
      `<div align="center" style="text-align:center">${lines([p.photo, p.name, p.under, p.contacts.join(' &middot; ')])}</div>`,
  },
  short: {
    name: tr`Breve`,
    draw: (p) => lines([[p.name, p.under].filter(Boolean).join(' &middot; '), p.contacts.join(' &middot; ')]),
  },
};

/** `photo`: a `data:` address, or empty. `social`: the row of icons, already made. */
export function drawSignature(d: SignatureDetails, s: SignatureStyle, photo: string, social: string): string {
  const t = (k: keyof SignatureDetails) => escapeHtml(d[k].trim());
  const link = (kind: string, k: keyof SignatureDetails) => {
    const href = linkOf({ kind, to: d[k] });
    return href ? `<a href="${escapeHtml(href)}" style="color:${s.color};text-decoration:none">${t(k)}</a>` : t(k);
  };
  const body = (LAYOUTS[s.layout] ?? LAYOUTS.side!).draw({
    photo:
      photo &&
      `<img src="${escapeHtml(photo)}" alt="${t('name')}" width="${s.photo}" style="width:${s.photo}px;height:auto;max-width:100%">`,
    name: t('name') && `<b style="color:${s.color};font-size:${Math.round(s.size * 1.2)}px">${t('name')}</b>`,
    under: [t('role'), t('company')].filter(Boolean).join(', '),
    contacts: [link('phone', 'phone'), link('email', 'email'), link('site', 'site'), t('address')].filter(Boolean),
    color: s.color,
  });
  const font = FONTS[s.font] ? `font-family:${FONTS[s.font]!.replace(/"/g, "'")};` : '';
  return `${t('greeting') ? `<div>${t('greeting')}</div><div><br></div>` : ''}<div style="${font}font-size:${s.size}px;line-height:1.45">${body}${social}</div>`;
}
