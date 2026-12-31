import type { Plugin } from 'vite';

const ALWAYS = ['/manifest.webmanifest', '/favicon.svg', '/icons/icon-192.png', '/icons/apple-touch-icon.png'];

/** offline.json: the files the page needs to open without the server (web/src/offline/page.ts). Swagger, which only the API documentation uses, isn't among them, and neither is the PDF reader, which is big. */
export const offlineFiles = (): Plugin => ({
  name: 'posta-offline-files',
  apply: 'build',
  enforce: 'post',
  generateBundle(_, bundle) {
    /** The files reached from a page, starting from its own. */
    const reached = (docs: boolean) => {
      const found = new Set<string>();
      const follow = (f: string) => {
        const c = bundle[f];
        if (found.has(f) || c?.type !== 'chunk') return;
        found.add(f);
        c.viteMetadata?.importedCss.forEach((x) => found.add(x));
        [...c.imports, ...c.dynamicImports].forEach(follow);
      };
      for (const c of Object.values(bundle))
        if (c.type === 'chunk' && c.isEntry && !!c.facadeModuleId?.includes('api-docs') === docs) follow(c.fileName);
      return found;
    };
    const app = reached(false);
    const docs = reached(true);
    const files = Object.keys(bundle).filter(
      (f) =>
        /^assets\/.*\.(js|css|woff2?|svg|png)$/.test(f) && !/^assets\/pdf/i.test(f) && (app.has(f) || !docs.has(f)),
    );
    this.emitFile({
      type: 'asset',
      fileName: 'offline.json',
      source: JSON.stringify([...files.map((f) => `/${f}`).sort(), ...ALWAYS]),
    });
  },
});
