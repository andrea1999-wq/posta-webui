const CHIAVE = 'posta-invito';

/** The secret in an invitation link (#invito=…). It comes after the # so that it's never sent with the page's address. */
export const codiceInvito = (hash: string): string | null => /^#invito=([\w-]{43})$/.exec(hash)?.[1] ?? null;

/** Takes the invitation off the address, where the history would keep it, and holds it for this tab. */
export function prendiInvito() {
  const c = codiceInvito(window.location.hash);
  if (c) {
    sessionStorage.setItem(CHIAVE, c);
    window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search);
  }
  // Opened in a tab where Posta was already open: the page doesn't reload by itself.
  window.addEventListener('hashchange', () => codiceInvito(window.location.hash) && window.location.reload());
}
export const invitoInAttesa = (): string | null => sessionStorage.getItem(CHIAVE);
export const dimenticaInvito = () => sessionStorage.removeItem(CHIAVE);
