import { createElement, Fragment, type ReactNode } from 'react';

/**
 * Le lingue di Posta. I testi si scrivono in italiano nel codice e fanno da chiave: le altre lingue
 * stanno in testi/en.json e testi/de.json, scaricate solo se servono. Una prova controlla che non manchi niente.
 */
export type Lingua = 'it' | 'en' | 'de';
export const NOMI_LINGUE: [Lingua, string][] = [['it', 'Italiano'], ['en', 'English'], ['de', 'Deutsch']];
const PREDEFINITA: Record<Lingua, string> = { it: 'it-IT', en: 'en-GB', de: 'de-DE' };

const nota = (x: string | null | undefined): x is Lingua => !!x && NOMI_LINGUE.some(([l]) => l === x);

/** La lingua scelta nelle impostazioni, altrimenti la prima del dispositivo che Posta conosce, altrimenti l'inglese. */
export function decidi(scelta: string | null, dispositivo: readonly string[]): { lingua: Lingua; locale: string } {
  const breve = (l: string) => l.toLowerCase().split(/[-_]/)[0]!;
  const lingua = nota(scelta) ? scelta : (dispositivo.map(breve).find(nota) ?? 'en');
  // "de-CH" e "en-US" scrivono date e ore a modo loro: vale la variante del dispositivo.
  return { lingua, locale: dispositivo.find((l) => breve(l) === lingua && l.length > 2) ?? PREDEFINITA[lingua] };
}

/** Sta in un cookie perché serve anche fuori da qui: alle app per PC e Android e alle poche pagine scritte dal server. */
const sceltaSalvata = () => /(?:^|; )posta_lingua=(\w+)/.exec(typeof document === 'undefined' ? '' : document.cookie)?.[1] ?? null;
const salvaScelta = (l: string | null) => {
  document.cookie = `posta_lingua=${l ?? ''}; path=/; max-age=${l ? 34_560_000 : 0}; samesite=lax${location.protocol === 'https:' ? '; secure' : ''}`;
};

const adesso = decidi(sceltaSalvata(), typeof navigator === 'undefined' ? [] : (navigator.languages ?? [navigator.language]));
export const LINGUA_ORA: Lingua = adesso.lingua;
/** Lingua di date, ore e numeri. */
export const LOCALE = adesso.locale;
/** Le 9:05 si scrivono "09:05", ma "9:05 AM" dove le ore sono dodici. */
export const ORA: Intl.DateTimeFormatOptions = { hour: new Intl.DateTimeFormat(LOCALE, { hour: 'numeric' }).resolvedOptions().hour12 ? 'numeric' : '2-digit', minute: '2-digit' };

let testi: Record<string, string> = {};

/** Da chiamare prima di caricare l'interfaccia: molti testi si leggono una volta sola, all'avvio. */
export async function preparaLingua(): Promise<void> {
  document.documentElement.lang = LINGUA_ORA;
  // I browser tengono un cookie al massimo tredici mesi: a ogni apertura riparte da capo.
  if (nota(sceltaSalvata())) salvaScelta(LINGUA_ORA);
  if (LINGUA_ORA === 'it') return;
  testi = (LINGUA_ORA === 'de' ? await import('./testi/de.json') : await import('./testi/en.json')).default;
}

/** Mette da parte la scelta (null: come il dispositivo) e, se la lingua cambia, ricarica la pagina. */
export function usaLingua(scelta: Lingua | null): void {
  if (sceltaSalvata() === scelta) return;
  salvaScelta(scelta);
  if (decidi(sceltaSalvata(), navigator.languages).lingua !== LINGUA_ORA) window.location.reload();
}

/**
 * tr`Ciao ${nome}` cerca «Ciao {0}»: i segnaposto si possono spostare, e i valori non vengono riletti.
 * Dopo § si dice quale senso è, quando l'italiano usa una parola sola: «Annulla» e «Annulla§disfa».
 */
const chiave = (s: TemplateStringsArray) => s.reduce((k, p, i) => k + (i ? `{${i - 1}}` : '') + p, '');
const pezzi = (s: TemplateStringsArray) => {
  const k = chiave(s);
  return (testi[k] ?? k.replace(/§.*/, '')).split(/\{(\d)\}/);
};

export const tr = (s: TemplateStringsArray, ...v: unknown[]): string =>
  pezzi(s).map((p, i) => (i % 2 ? String(v[Number(p)] ?? '') : p)).join('');

/** Come tr, quando fra i valori ci sono pezzi di pagina: tr`Scrivi a ${<b>Ada</b>}`. */
export const trn = (s: TemplateStringsArray, ...v: ReactNode[]): ReactNode =>
  createElement(Fragment, null, ...pezzi(s).map((p, i) => (i % 2 ? v[Number(p)] : p)));

/** Un numero scritto come si usa nella lingua: 1.234 o 1,234. */
export const num = (n: number): string => n.toLocaleString(LOCALE);
