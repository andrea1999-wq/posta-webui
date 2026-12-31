import { tr } from './language';
/** The Android app (android/): downloads attachments by itself and has a settings screen. */
export const appAndroid = (ua: string): boolean => /\bPostaApp\//.test(ua) && /Android/.test(ua);

/** Version of the PC or Android app the page runs in; null in the browser. */
export const appVersion = (ua: string): string | null => /\bPostaApp\/(\d+\.\d+\.\d+)/.exec(ua)?.[1] ?? null;

export function newest(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number)) as [number[], number[]];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return (x[i] ?? 0) > (y[i] ?? 0);
  return false;
}

/** From this version on the apps open the update search from here. */
export const canSearchUpdates = (version: string): boolean => !newest('0.3.2', version);

/** "Chrome on Android" from a User-Agent: enough to recognise one's own devices. */
export function deviceName(ua: string): string {
  const browser = /\bPostaApp\//.test(ua)
    ? 'App'
    : /Edg\//.test(ua)
      ? 'Edge'
      : /OPR\//.test(ua)
        ? 'Opera'
        : /Firefox\/|FxiOS/.test(ua)
          ? 'Firefox'
          : /Chrome\/|CriOS/.test(ua)
            ? 'Chrome'
            : /Safari\//.test(ua)
              ? 'Safari'
              : null;
  const system = /Android/.test(ua)
    ? 'Android'
    : /iPhone|iPad/.test(ua)
      ? tr`iPhone o iPad`
      : /Windows/.test(ua)
        ? 'Windows'
        : /Mac OS X/.test(ua)
          ? 'Mac'
          : /Linux/.test(ua)
            ? 'Linux'
            : null;
  if (browser && system) return tr`${browser} su ${system}`;
  return browser ?? system ?? tr`Dispositivo sconosciuto`;
}
