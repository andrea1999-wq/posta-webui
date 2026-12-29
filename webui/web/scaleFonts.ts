import type { Plugin } from 'vite';

/** Multiplies the pixel sizes of `font-size` and `font` by `--testo`, the text size chosen in the settings. Line heights without a unit follow by themselves. */
export const scala = (css: string): string =>
  css.replace(/(?<![\w-])(font(?:-size)?\s*:)([^;{}]+)/g, (_, nome: string, valore: string) => nome + valore.replace(/(\d+(?:\.\d+)?)px/g, 'calc($1px * var(--testo, 1))'));

/** With the whole interface enlarged (`zoom` on the page, see uiSize.ts) `100dvh` would no longer be one screen: sizes in viewport units are divided by the same amount, where the browser enlarges them too (Chrome does, Safari doesn't). Not in media queries, which look at the real screen. */
export const scalaSchermo = (css: string): string =>
  css.replace(/(^|[{;])([^{};@]*:)([^{};]*)/g, (_, inizio: string, nome: string, valore: string) => inizio + nome + valore.replace(/(?<![\w.-])(\d+(?:\.\d+)?(?:[dsl]?v[hw]|vmax|vmin))\b/g, 'calc($1 / var(--scala-vista, 1))'));

export const scalaCaratteri = (): Plugin => ({
  name: 'posta-text-size',
  enforce: 'pre',
  transform: (codice, id) => (/\/src\/styles\/[\w-]+\.css(\?|$)/.test(id) ? { code: scalaSchermo(scala(codice)), map: null } : undefined),
});
