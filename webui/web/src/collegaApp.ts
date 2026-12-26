const CHIAVE = 'posta-app';

/** L'impronta mandata dall'app: SHA-256 in base64url. Tutto il resto si ignora. */
export function parametroApp(search: string): { impronta: string | null; search: string } | null {
  const p = new URLSearchParams(search);
  const v = p.get('app');
  if (v === null) return null;
  p.delete('app');
  const resto = p.toString();
  return { impronta: /^[\w-]{43}$/.test(v) ? v : null, search: resto ? `?${resto}` : '' };
}
/** Toglie la richiesta dall'indirizzo e la tiene per questa scheda, così sopravvive all'accesso. */
export function prendiApp() {
  const r = parametroApp(window.location.search);
  if (!r) return;
  if (r.impronta) sessionStorage.setItem(CHIAVE, r.impronta);
  window.history.replaceState(window.history.state, '', window.location.pathname + r.search + window.location.hash);
}
export const appInAttesa = (): string | null => sessionStorage.getItem(CHIAVE);
export const dimenticaApp = () => sessionStorage.removeItem(CHIAVE);
