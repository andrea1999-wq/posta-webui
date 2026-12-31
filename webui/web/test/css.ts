import { readFileSync } from 'node:fs';
import path from 'node:path';

const dir = path.join(import.meta.dirname, '../src/styles');
/** One rule on one line, however the file is laid out: what the tests look for doesn't depend on the formatting. */
const onOneLine = (text: string) =>
  text
    .replace(/\{\s*([^{}]*?)\s*\}/g, (_, rules: string) => `{ ${rules.replace(/\s*\n\s*/g, ' ')} }`)
    .replace(/,\n\s*/g, ', ');
/** The whole style, its files one after the other as the page loads them. */
export const css = [...readFileSync(path.join(dir, 'index.ts'), 'utf8').matchAll(/^import '\.\/([\w-]+\.css)';$/gm)]
  .map((m) => onOneLine(readFileSync(path.join(dir, m[1]!), 'utf8')))
  .join('\n');
