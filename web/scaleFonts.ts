import type { Plugin } from 'vite';

/** Multiplies the pixel sizes of `font-size` and `font` by `--testo`, the text size chosen in the settings. Line heights without a unit follow by themselves. */
export const scala = (css: string): string =>
  css.replace(/(?<![\w-])(font(?:-size)?\s*:)([^;{}]+)/g, (_, nome: string, valore: string) => nome + valore.replace(/(\d+(?:\.\d+)?)px/g, 'calc($1px * var(--testo, 1))'));

export const scalaCaratteri = (): Plugin => ({
  name: 'posta-text-size',
  enforce: 'pre',
  transform: (codice, id) => (/\/src\/styles\.css(\?|$)/.test(id) ? { code: scala(codice), map: null } : undefined),
});
