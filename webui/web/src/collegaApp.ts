const CHIAVE = 'posta-app';

/** The fingerprint sent by the app: SHA-256 in base64url. Anything else is ignored. */
export function parametroApp(search: string): { impronta: string | null; search: string } | null {
  const p = new URLSearchParams(search);
  const v = p.get('app');
  if (v === null) return null;
  p.delete('app');
  const resto = p.toString();
  return { impronta: /^[\w-]{43}$/.test(v) ? v : null, search: resto ? `?${resto}` : '' };
}
/** Takes the request off the address and keeps it for this tab, so it survives the sign-in. */
export function prendiApp() {
  const r = parametroApp(window.location.search);
  if (!r) return;
  if (r.impronta) sessionStorage.setItem(CHIAVE, r.impronta);
  window.history.replaceState(window.history.state, '', window.location.pathname + r.search + window.location.hash);
}
export const appInAttesa = (): string | null => sessionStorage.getItem(CHIAVE);
export const dimenticaApp = () => sessionStorage.removeItem(CHIAVE);
