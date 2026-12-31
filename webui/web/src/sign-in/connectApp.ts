const KEY = 'posta-app';

/** The fingerprint sent by the app: SHA-256 in base64url. Anything else is ignored. */
export function appParameter(search: string): { fingerprint: string | null; search: string } | null {
  const p = new URLSearchParams(search);
  const v = p.get('app');
  if (v === null) return null;
  p.delete('app');
  const rest = p.toString();
  return { fingerprint: /^[\w-]{43}$/.test(v) ? v : null, search: rest ? `?${rest}` : '' };
}
/** Takes the request off the address and keeps it for this tab, so it survives the sign-in. */
export function takeApp() {
  const r = appParameter(window.location.search);
  if (!r) return;
  if (r.fingerprint) sessionStorage.setItem(KEY, r.fingerprint);
  window.history.replaceState(window.history.state, '', window.location.pathname + r.search + window.location.hash);
}
export const waitingApp = (): string | null => sessionStorage.getItem(KEY);
export const forgetApp = () => sessionStorage.removeItem(KEY);
