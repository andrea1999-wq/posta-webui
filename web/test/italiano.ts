// Le prove leggono i testi in italiano: la lingua di Node cambia da un computer all'altro.
Object.defineProperty(globalThis, 'navigator', { value: { language: 'it-IT', languages: ['it-IT'] }, configurable: true });
