/** What the documentation page of the API may do (see page.ts): apart from the page, to be tested without a browser. */
export type DocLang = 'it' | 'en';

/** The description comes in two languages: whoever reads German gets English. */
export const docLang = (asked: string | null, appLang: string): DocLang => ((asked ?? appLang) === 'it' ? 'it' : 'en');

interface Description {
  paths: Record<string, Record<string, { 'x-posta-try'?: boolean }>>;
}
/** Only what reads can be tried: here the calls act on the user's real mail. */
export const canTry = (d: Description, path: string, method: string): boolean =>
  method.toLowerCase() === 'get' && d.paths[path]?.[method.toLowerCase()]?.['x-posta-try'] === true;

/** Second barrier, on the request about to leave: whatever the page shows, nothing but a GET to this very server. */
export function checked<T extends { url: string; method?: string; headers?: Record<string, string> }>(
  r: T,
  origin: string,
  lang: DocLang,
): T {
  if ((r.method ?? 'GET').toUpperCase() !== 'GET' || new URL(r.url, origin).origin !== origin)
    throw new Error('GET only');
  r.headers = { ...r.headers, 'x-lingua': lang };
  return r;
}
