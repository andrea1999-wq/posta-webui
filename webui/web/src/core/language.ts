import { createElement, Fragment, type ReactNode } from 'react';

/**
 * Posta's languages. Texts are written in Italian in the code and act as the key: the other languages
 * are in i18n/en.json and i18n/de.json, downloaded only if needed. A test checks nothing is missing.
 */
export type Lingua = 'it' | 'en' | 'de';
export const NOMI_LINGUE: [Lingua, string][] = [['it', 'Italiano'], ['en', 'English'], ['de', 'Deutsch']];
const PREDEFINITA: Record<Lingua, string> = { it: 'it-IT', en: 'en-GB', de: 'de-DE' };

const nota = (x: string | null | undefined): x is Lingua => !!x && NOMI_LINGUE.some(([l]) => l === x);

/** The language chosen in the settings, otherwise the device's first that Posta knows, otherwise English. */
export function decidi(scelta: string | null, dispositivo: readonly string[]): { lingua: Lingua; locale: string } {
  const breve = (l: string) => l.toLowerCase().split(/[-_]/)[0]!;
  const lingua = nota(scelta) ? scelta : (dispositivo.map(breve).find(nota) ?? 'en');
  // "de-CH" and "en-US" write dates and times their own way: the device's variant applies.
  return { lingua, locale: dispositivo.find((l) => breve(l) === lingua && l.length > 2) ?? PREDEFINITA[lingua] };
}

/** It's in a cookie because it's needed outside too: by the PC and Android apps and the few pages written by the server. */
const sceltaSalvata = () => /(?:^|; )posta_lingua=(\w+)/.exec(typeof document === 'undefined' ? '' : document.cookie)?.[1] ?? null;
const salvaScelta = (l: string | null) => {
  document.cookie = `posta_lingua=${l ?? ''}; path=/; max-age=${l ? 34_560_000 : 0}; samesite=lax${location.protocol === 'https:' ? '; secure' : ''}`;
};

const adesso = decidi(sceltaSalvata(), typeof navigator === 'undefined' ? [] : (navigator.languages ?? [navigator.language]));
export const LINGUA_ORA: Lingua = adesso.lingua;
/** Language of dates, times and numbers. */
export const LOCALE = adesso.locale;
/** 9:05 is written "09:05", but "9:05 AM" where hours are twelve. */
export const ORA: Intl.DateTimeFormatOptions = { hour: new Intl.DateTimeFormat(LOCALE, { hour: 'numeric' }).resolvedOptions().hour12 ? 'numeric' : '2-digit', minute: '2-digit' };

let testi: Record<string, string> = {};

/** To be called before loading the interface: many texts are read only once, at startup. */
export async function preparaLingua(): Promise<void> {
  document.documentElement.lang = LINGUA_ORA;
  // Browsers keep a cookie thirteen months at most: every opening starts it over.
  if (nota(sceltaSalvata())) salvaScelta(LINGUA_ORA);
  if (LINGUA_ORA === 'it') return;
  testi = (LINGUA_ORA === 'de' ? await import('./i18n/de.json') : await import('./i18n/en.json')).default;
}

/** Stores the choice (null: like the device) and, if the language changes, reloads the page. */
export function usaLingua(scelta: Lingua | null): void {
  if (sceltaSalvata() === scelta) return;
  salvaScelta(scelta);
  if (decidi(sceltaSalvata(), navigator.languages).lingua !== LINGUA_ORA) window.location.reload();
}

/**
 * tr`Ciao ${nome}` looks up «Ciao {0}»: placeholders can move, and values aren't read again.
 * After § comes which meaning it is, when Italian uses a single word: «Annulla» and «Annulla§disfa».
 */
const chiave = (s: TemplateStringsArray) => s.reduce((k, p, i) => k + (i ? `{${i - 1}}` : '') + p, '');
const pezzi = (s: TemplateStringsArray) => {
  const k = chiave(s);
  return (testi[k] ?? k.replace(/§.*/, '')).split(/\{(\d)\}/);
};

export const tr = (s: TemplateStringsArray, ...v: unknown[]): string =>
  pezzi(s).map((p, i) => (i % 2 ? String(v[Number(p)] ?? '') : p)).join('');

/** Like tr, when the values include pieces of page: tr`Scrivi a ${<b>Ada</b>}`. */
export const trn = (s: TemplateStringsArray, ...v: ReactNode[]): ReactNode =>
  createElement(Fragment, null, ...pezzi(s).map((p, i) => (i % 2 ? v[Number(p)] : p)));

/** A number written the language's way: 1.234 or 1,234. */
export const num = (n: number): string => n.toLocaleString(LOCALE);
