import { createElement, Fragment, type ReactNode } from 'react';

/**
 * Posta's languages. Texts are written in Italian in the code and act as the key: the other languages
 * are in i18n/en.json and i18n/de.json, downloaded only if needed. A test checks nothing is missing.
 */
export type Language = 'it' | 'en' | 'de';
export const LANGUAGE_NAMES: [Language, string][] = [
  ['it', 'Italiano'],
  ['en', 'English'],
  ['de', 'Deutsch'],
];
const DEFAULT: Record<Language, string> = { it: 'it-IT', en: 'en-GB', de: 'de-DE' };

const isKnown = (x: string | null | undefined): x is Language => !!x && LANGUAGE_NAMES.some(([l]) => l === x);

/** The language chosen in the settings, otherwise the device's first that Posta knows, otherwise English. */
export function decide(choice: string | null, device: readonly string[]): { language: Language; local: string } {
  const brief = (l: string) => l.toLowerCase().split(/[-_]/)[0]!;
  const language = isKnown(choice) ? choice : (device.map(brief).find(isKnown) ?? 'en');
  // "de-CH" and "en-US" write dates and times their own way: the device's variant applies.
  return { language, local: device.find((l) => brief(l) === language && l.length > 2) ?? DEFAULT[language] };
}

/** It's in a cookie because it's needed outside too: by the PC and Android apps and the few pages written by the server. */
const savedChoice = () =>
  /(?:^|; )posta_lingua=(\w+)/.exec(typeof document === 'undefined' ? '' : document.cookie)?.[1] ?? null;
const saveChoice = (l: string | null) => {
  document.cookie = `posta_lingua=${l ?? ''}; path=/; max-age=${l ? 34_560_000 : 0}; samesite=lax${location.protocol === 'https:' ? '; secure' : ''}`;
};

const current = decide(
  savedChoice(),
  typeof navigator === 'undefined' ? [] : (navigator.languages ?? [navigator.language]),
);
export const CURRENT_LANGUAGE: Language = current.language;
/** Language of dates, times and numbers. */
export const LOCALE = current.local;
/** 9:05 is written "09:05", but "9:05 AM" where hours are twelve. */
export const NOW: Intl.DateTimeFormatOptions = {
  hour: new Intl.DateTimeFormat(LOCALE, { hour: 'numeric' }).resolvedOptions().hour12 ? 'numeric' : '2-digit',
  minute: '2-digit',
};

let texts: Record<string, string> = {};

/** To be called before loading the interface: many texts are read only once, at startup. */
export async function prepareLanguage(): Promise<void> {
  document.documentElement.lang = CURRENT_LANGUAGE;
  // Browsers keep a cookie thirteen months at most: every opening starts it over.
  if (isKnown(savedChoice())) saveChoice(CURRENT_LANGUAGE);
  if (CURRENT_LANGUAGE === 'it') return;
  texts = (CURRENT_LANGUAGE === 'de' ? await import('./i18n/de.json') : await import('./i18n/en.json')).default;
}

/** Stores the choice (null: like the device) and, if the language changes, reloads the page. */
export function applyLanguage(choice: Language | null): void {
  if (savedChoice() === choice) return;
  saveChoice(choice);
  if (decide(savedChoice(), navigator.languages).language !== CURRENT_LANGUAGE) window.location.reload();
}

/**
 * tr`Ciao ${nome}` looks up «Ciao {0}»: placeholders can move, and values aren't read again.
 * After § comes which meaning it is, when Italian uses a single word: «Annulla» and «Annulla§disfa».
 */
const key = (s: TemplateStringsArray) => s.reduce((k, p, i) => k + (i ? `{${i - 1}}` : '') + p, '');
const pieces = (s: TemplateStringsArray) => {
  const k = key(s);
  return (texts[k] ?? k.replace(/§.*/, '')).split(/\{(\d)\}/);
};

export const tr = (s: TemplateStringsArray, ...v: unknown[]): string =>
  pieces(s)
    .map((p, i) => (i % 2 ? String(v[Number(p)] ?? '') : p))
    .join('');

/** Like tr, when the values include pieces of page: tr`Scrivi a ${<b>Ada</b>}`. */
export const trn = (s: TemplateStringsArray, ...v: ReactNode[]): ReactNode =>
  createElement(Fragment, null, ...pieces(s).map((p, i) => (i % 2 ? v[Number(p)] : p)));

/** A number written the language's way: 1.234 or 1,234. */
export const num = (n: number): string => n.toLocaleString(LOCALE);
