import { tr } from './language';
/** The Android app (android/): downloads attachments by itself and has a settings screen. */
export const appAndroid = (ua: string): boolean => /\bPostaApp\//.test(ua) && /Android/.test(ua);

/** Version of the PC or Android app the page runs in; null in the browser. */
export const versioneApp = (ua: string): string | null => /\bPostaApp\/(\d+\.\d+\.\d+)/.exec(ua)?.[1] ?? null;

export function piuNuova(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number)) as [number[], number[]];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return (x[i] ?? 0) > (y[i] ?? 0);
  return false;
}

/** From this version on the apps open the update search from here. */
export const cercaDaQui = (versione: string): boolean => !piuNuova('0.3.2', versione);

/**
 * From this version on the PC app saves files by itself: in the folder chosen there, opening a PDF with the PC's reader.
 * What to do beyond that is written in front of the name (see `perApp` in download.ts).
 */
export const appSalva = (ua: string): boolean => {
  const v = versioneApp(ua);
  return !!v && !/Android/.test(ua) && !piuNuova('0.34.0', v);
};

/** "Chrome on Android" from a User-Agent: enough to recognise one's own devices. */
export function nomeDispositivo(ua: string): string {
  const browser = /\bPostaApp\//.test(ua) ? 'App' : /Edg\//.test(ua) ? 'Edge' : /OPR\//.test(ua) ? 'Opera' : /Firefox\/|FxiOS/.test(ua) ? 'Firefox' : /Chrome\/|CriOS/.test(ua) ? 'Chrome' : /Safari\//.test(ua) ? 'Safari' : null;
  const sistema = /Android/.test(ua) ? 'Android' : /iPhone|iPad/.test(ua) ? tr`iPhone o iPad` : /Windows/.test(ua) ? 'Windows' : /Mac OS X/.test(ua) ? 'Mac' : /Linux/.test(ua) ? 'Linux' : null;
  if (browser && sistema) return tr`${browser} su ${sistema}`;
  return browser ?? sistema ?? tr`Dispositivo sconosciuto`;
}
