import { readdirSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

/** A hook after an early return: the first time it is reached React stops and the whole page goes blank. Lines at the first level of each function. */
export function lateHooks(text: string): string[] {
  const l: string[] = [];
  let signedOut = false;
  let inside = false;
  for (const row of text.split(/\r?\n/)) {
    if (/^\S/.test(row) && !/^[})\]]/.test(row)) signedOut = inside = false;
    if (/^ {2}if \(/.test(row)) inside = true;
    if (/^ {2}(if \(|\)).*\breturn\b/.test(row) || (inside && /^ {4}return\b/.test(row))) signedOut = true;
    if (/^ {2}\}/.test(row) || (/^ {2}\S/.test(row) && !/^ {2}if \(/.test(row))) inside = false;
    if (signedOut && /^ {2}((?:const .*|[}\]].*)= )?use[A-Z]\w*(<.*>)?\(/.test(row)) l.push(row.trim());
  }
  return l;
}

it('nessun hook dopo un’uscita anticipata', () => {
  expect(lateHooks('function A() {\n  if (!x) return null;\n  const [a, b] = useState(1);\n}')).toHaveLength(1);
  expect(lateHooks('function A() {\n  if (!x) {\n    return null;\n  }\n  useEffect(() => {});\n}')).toHaveLength(1);
  expect(
    lateHooks('function A() {\n  if (\n    !x ||\n    !y\n  ) return null;\n  const {\n    a,\n  } = useThing();\n}'),
  ).toHaveLength(1);
  expect(
    lateHooks(
      'function A() {\n  const [a, b] = useState(1);\n  if (!x) return null;\n}\nfunction B() {\n  useEffect(() => {});\n}',
    ),
  ).toEqual([]);
  const here = new URL('../src/', import.meta.url);
  const file = readdirSync(here, { recursive: true, encoding: 'utf8' }).filter((f) => /\.tsx?$/.test(f));
  expect(file.length).toBeGreaterThan(40);
  expect(file.flatMap((f) => lateHooks(readFileSync(new URL(f, here), 'utf8')).map((r) => `${f}: ${r}`))).toEqual([]);
});
