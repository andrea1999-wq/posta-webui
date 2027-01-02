const KEY = 'posta-assistente';
/** Where an assistant sends the user to ask for the permission (OAuth): the server describes it to them. */
const PAGE = '/oauth/authorize';

/** What the assistant asks, as written in the address; null if this isn't that page. */
export function assistantRequest(pathname: string, search: string): string | null {
  if (pathname.replace(/\/+$/, '') !== PAGE) return null;
  return new URLSearchParams(search).toString();
}
/** Takes the request off the address and keeps it for this tab, so it survives the sign-in. */
export function takeAssistant() {
  const r = assistantRequest(window.location.pathname, window.location.search);
  if (r === null) return;
  sessionStorage.setItem(KEY, r);
  window.history.replaceState(window.history.state, '', '/');
}
export const waitingAssistant = (): string | null => sessionStorage.getItem(KEY);
export const forgetAssistant = () => sessionStorage.removeItem(KEY);
