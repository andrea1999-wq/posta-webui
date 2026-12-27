import type { Plugin } from 'vite';

/** offline.json: the files the page needs to open without the server (see web/src/offlineCollect.ts). Reading PDFs isn't among them: attachments come from the server. */
export const offlineFiles = (): Plugin => ({
  name: 'posta-offline-files',
  apply: 'build',
  enforce: 'post',
  generateBundle(_, bundle) {
    const files = Object.keys(bundle).filter((f) => /^assets\/.*\.(js|css|woff2?|svg|png)$/.test(f) && !/^assets\/pdf/i.test(f));
    this.emitFile({ type: 'asset', fileName: 'offline.json', source: JSON.stringify([...files.map((f) => `/${f}`).sort(), '/manifest.webmanifest', '/favicon.svg', '/icons/icon-192.png', '/icons/apple-touch-icon.png']) });
  },
});
