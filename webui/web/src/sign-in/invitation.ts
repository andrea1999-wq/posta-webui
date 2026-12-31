const KEY = 'posta-invito';

/** The secret in an invitation link (#invito=…). It comes after the # so that it's never sent with the page's address. */
export const inviteCode = (hash: string): string | null => /^#invito=([\w-]{43})$/.exec(hash)?.[1] ?? null;

/** Takes the invitation off the address, where the history would keep it, and holds it for this tab. */
export function takeInvite() {
  const c = inviteCode(window.location.hash);
  if (c) {
    sessionStorage.setItem(KEY, c);
    window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search);
  }
  // Opened in a tab where Posta was already open: the page doesn't reload by itself.
  window.addEventListener('hashchange', () => inviteCode(window.location.hash) && window.location.reload());
}
export const waitingInvite = (): string | null => sessionStorage.getItem(KEY);
export const forgetInvite = () => sessionStorage.removeItem(KEY);
