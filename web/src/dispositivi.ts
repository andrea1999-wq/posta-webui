import { tr } from './lingua';
/** L'app per Android (android/): scarica gli allegati da sola e ha una schermata di impostazioni. */
export const appAndroid = (ua: string): boolean => /\bPostaApp\//.test(ua) && /Android/.test(ua);

/** Versione dell'app per PC o Android in cui gira la pagina; null nel browser. */
export const versioneApp = (ua: string): string | null => /\bPostaApp\/(\d+\.\d+\.\d+)/.exec(ua)?.[1] ?? null;

export function piuNuova(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number)) as [number[], number[]];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return (x[i] ?? 0) > (y[i] ?? 0);
  return false;
}

/** Da questa versione le app aprono da qui la ricerca degli aggiornamenti. */
export const cercaDaQui = (versione: string): boolean => !piuNuova('0.3.2', versione);

/** "Chrome su Android" da uno User-Agent: basta a riconoscere i propri dispositivi. */
export function nomeDispositivo(ua: string): string {
  const browser = /\bPostaApp\//.test(ua) ? 'App' : /Edg\//.test(ua) ? 'Edge' : /OPR\//.test(ua) ? 'Opera' : /Firefox\/|FxiOS/.test(ua) ? 'Firefox' : /Chrome\/|CriOS/.test(ua) ? 'Chrome' : /Safari\//.test(ua) ? 'Safari' : null;
  const sistema = /Android/.test(ua) ? 'Android' : /iPhone|iPad/.test(ua) ? tr`iPhone o iPad` : /Windows/.test(ua) ? 'Windows' : /Mac OS X/.test(ua) ? 'Mac' : /Linux/.test(ua) ? 'Linux' : null;
  if (browser && sistema) return tr`${browser} su ${sistema}`;
  return browser ?? sistema ?? tr`Dispositivo sconosciuto`;
}
