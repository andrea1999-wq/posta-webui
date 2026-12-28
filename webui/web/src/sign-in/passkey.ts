import { api } from '../core/api';
import { appAndroid } from '../core/devices';
import { tr } from '../core/language';

/**
 * Passkeys: you sign in with the device's fingerprint, face or PIN. The key stays there, the server only has the public one.
 * In the Android app the page can't use them: there's the app lock.
 */
export const passkeyPossibili = (): boolean => typeof PublicKeyCredential !== 'undefined' && !!navigator.credentials && !appAndroid(navigator.userAgent);

const da = (s: string) => Uint8Array.from(atob(s.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));
const a = (b: ArrayBuffer) => btoa(Array.from(new Uint8Array(b), (x) => String.fromCharCode(x)).join('')).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');

/** The message for the reader; null if they just closed the window. */
export function spiegaPasskey(err: unknown): string | null {
  const nome = (err as Error).name;
  if (nome === 'NotAllowedError' || nome === 'AbortError') return null;
  if (nome === 'InvalidStateError') return tr`Su questo dispositivo c'è già una passkey per Posta.`;
  if (nome === 'NotSupportedError' || nome === 'ConstraintError') return tr`Questo dispositivo non può creare passkey: serve un blocco con impronta, volto o PIN.`;
  return (err as Error).message;
}

export async function creaPasskey(password: string, code: string, nome: string) {
  const s = await api.passkeyStart(password, code);
  const c = (await navigator.credentials.create({
    publicKey: {
      challenge: da(s.challenge),
      rp: { id: s.rpId, name: 'Posta' },
      user: { id: da(s.userId), name: s.userName, displayName: s.userName },
      pubKeyCredParams: [-7, -257].map((alg) => ({ type: 'public-key', alg })),
      excludeCredentials: s.exclude.map((id) => ({ type: 'public-key', id: da(id) })),
      authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required' },
      attestation: 'none',
      timeout: 240_000,
    },
  })) as PublicKeyCredential | null;
  const r = c?.response as AuthenticatorAttestationResponse | undefined;
  const k = r?.getPublicKey?.();
  if (!c || !r || !k) throw new Error(tr`Questo browser non sa creare passkey per Posta.`);
  return api.addPasskey({ name: nome, id: a(c.rawId), clientData: a(r.clientDataJSON), authenticatorData: a(r.getAuthenticatorData()), publicKey: a(k), alg: r.getPublicKeyAlgorithm() });
}

export async function entraConPasskey() {
  const s = await api.passkeyLoginStart();
  const c = (await navigator.credentials.get({ publicKey: { challenge: da(s.challenge), rpId: s.rpId, userVerification: 'required', timeout: 240_000 } })) as PublicKeyCredential | null;
  if (!c) throw new Error(tr`Nessuna passkey scelta.`);
  const r = c.response as AuthenticatorAssertionResponse;
  return api.passkeyLogin({ id: a(c.rawId), clientData: a(r.clientDataJSON), authenticatorData: a(r.authenticatorData), signature: a(r.signature), userHandle: r.userHandle?.byteLength ? a(r.userHandle) : null });
}
