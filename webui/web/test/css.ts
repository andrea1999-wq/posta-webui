import { readFileSync } from 'node:fs';
import path from 'node:path';

const dir = path.join(import.meta.dirname, '../src/styles');
/** The whole style, its files one after the other as the page loads them. */
export const css = [...readFileSync(path.join(dir, 'index.ts'), 'utf8').matchAll(/^import '\.\/([\w-]+\.css)';$/gm)].map((m) => readFileSync(path.join(dir, m[1]!), 'utf8')).join('\n');
