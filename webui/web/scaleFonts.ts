import type { Plugin } from 'vite';

/** Multiplies the pixel sizes of `font-size` and `font` by `--testo`, the text size chosen in the settings. Line heights without a unit follow by themselves. */
export const scale = (css: string): string =>
  css.replace(
    /(?<![\w-])(font(?:-size)?\s*:)([^;{}]+)/g,
    (_, name: string, value: string) => name + value.replace(/(\d+(?:\.\d+)?)px/g, 'calc($1px * var(--testo, 1))'),
  );

/** With the whole interface enlarged (`zoom` on the page, see uiSize.ts) `100dvh` would no longer be one screen: sizes in viewport units are divided by the same amount, where the browser enlarges them too (Chrome does, Safari doesn't). Not in media queries, which look at the real screen. */
export const screenScale = (css: string): string =>
  css.replace(
    /(^|[{;])([^{};@]*:)([^{};]*)/g,
    (_, start: string, name: string, value: string) =>
      start +
      name +
      value.replace(/(?<![\w.-])(\d+(?:\.\d+)?(?:[dsl]?v[hw]|vmax|vmin))\b/g, 'calc($1 / var(--scala-vista, 1))'),
  );

export const fontScale = (): Plugin => ({
  name: 'posta-text-size',
  enforce: 'pre',
  transform: (code, id) =>
    /\/src\/styles\/[\w-]+\.css(\?|$)/.test(id) ? { code: screenScale(scale(code)), map: null } : undefined,
});
