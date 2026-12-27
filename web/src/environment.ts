/** What this browser is and can do. On its own: ios.ts needs it before the language is loaded, and push.ts brings half the app along. */
export interface PushEnvironment {
  secure: boolean;
  serviceWorker: boolean;
  pushManager: boolean;
  notification: boolean;
  permission: NotificationPermission | null;
  /** Opened inside the PC or Android app (app/ and android/). */
  app?: boolean;
  ios: boolean;
  standalone: boolean;
}

/** iPadOS reports itself as a Mac; touch support tells them apart. */
export function isIosDevice(userAgent: string, maxTouchPoints: number): boolean {
  return /iPhone|iPad|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1);
}

export function currentEnvironment(): PushEnvironment {
  const nav = navigator as Navigator & { standalone?: boolean };
  return {
    secure: window.isSecureContext,
    serviceWorker: 'serviceWorker' in navigator,
    pushManager: 'PushManager' in window,
    notification: 'Notification' in window,
    permission: 'Notification' in window ? Notification.permission : null,
    app: /\bPostaApp\//.test(navigator.userAgent),
    ios: isIosDevice(navigator.userAgent, navigator.maxTouchPoints ?? 0),
    standalone: window.matchMedia('(display-mode: standalone)').matches || nav.standalone === true,
  };
}
