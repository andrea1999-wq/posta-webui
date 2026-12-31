import { api } from '../core/api';
import { appAndroid } from '../core/devices';
import { tr } from '../core/language';

/**
 * Passkeys: you sign in with the device's fingerprint, face or PIN. The key stays there, the server only has the public one.
 * In the Android app the page can't use them: there's the app lock.
 */
export const passkeysPossible = (): boolean =>
  typeof PublicKeyCredential !== 'undefined' && !!navigator.credentials && !appAndroid(navigator.userAgent);

const fromBase64Url = (s: string) =>
  Uint8Array.from(atob(s.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));
const toBase64Url = (b: ArrayBuffer) =>
  btoa(Array.from(new Uint8Array(b), (x) => String.fromCharCode(x)).join(''))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replace(/=+$/, '');

/** The message for the reader; null if they just closed the window. */
export function explainPasskey(err: unknown): string | null {
  const name = (err as Error).name;
  if (name === 'NotAllowedError' || name === 'AbortError') return null;
  if (name === 'InvalidStateError') return tr`Su questo dispositivo c'è già una passkey per Posta.`;
  if (name === 'NotSupportedError' || name === 'ConstraintError')
    return tr`Questo dispositivo non può creare passkey: serve un blocco con impronta, volto o PIN.`;
  return (err as Error).message;
}

export async function createPasskey(password: string, code: string, name: string) {
  const s = await api.passkeyStart(password, code);
  const c = (await navigator.credentials.create({
    publicKey: {
      challenge: fromBase64Url(s.challenge),
      rp: { id: s.rpId, name: 'Posta' },
      user: { id: fromBase64Url(s.userId), name: s.userName, displayName: s.userName },
      pubKeyCredParams: [-7, -257].map((alg) => ({ type: 'public-key', alg })),
      excludeCredentials: s.exclude.map((id) => ({ type: 'public-key', id: fromBase64Url(id) })),
      authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required' },
      attestation: 'none',
      timeout: 240_000,
    },
  })) as PublicKeyCredential | null;
  const r = c?.response as AuthenticatorAttestationResponse | undefined;
  const k = r?.getPublicKey?.();
  if (!c || !r || !k) throw new Error(tr`Questo browser non sa creare passkey per Posta.`);
  return api.addPasskey({
    name: name,
    id: toBase64Url(c.rawId),
    clientData: toBase64Url(r.clientDataJSON),
    authenticatorData: toBase64Url(r.getAuthenticatorData()),
    publicKey: toBase64Url(k),
    alg: r.getPublicKeyAlgorithm(),
  });
}

export async function enterWithPasskey() {
  const s = await api.passkeyLoginStart();
  const c = (await navigator.credentials.get({
    publicKey: { challenge: fromBase64Url(s.challenge), rpId: s.rpId, userVerification: 'required', timeout: 240_000 },
  })) as PublicKeyCredential | null;
  if (!c) throw new Error(tr`Nessuna passkey scelta.`);
  const r = c.response as AuthenticatorAssertionResponse;
  return api.passkeyLogin({
    id: toBase64Url(c.rawId),
    clientData: toBase64Url(r.clientDataJSON),
    authenticatorData: toBase64Url(r.authenticatorData),
    signature: toBase64Url(r.signature),
    userHandle: r.userHandle?.byteLength ? toBase64Url(r.userHandle) : null,
  });
}
