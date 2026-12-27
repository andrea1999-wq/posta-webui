import { readdirSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

/** A hook after an early return: the first time it is reached React stops and the whole page goes blank. Lines at the first level of each function. */
export function tardivi(testo: string): string[] {
  const l: string[] = [];
  let uscito = false;
  let dentro = false;
  for (const riga of testo.split(/\r?\n/)) {
    if (/^\S/.test(riga) && !/^[})\]]/.test(riga)) uscito = dentro = false;
    if (/^ {2}if \(/.test(riga)) dentro = true;
    if (/^ {2}if \(.*\breturn\b/.test(riga) || (dentro && /^ {4}return\b/.test(riga))) uscito = true;
    if (/^ {2}\}/.test(riga) || (/^ {2}\S/.test(riga) && !/^ {2}if \(/.test(riga))) dentro = false;
    if (uscito && /^ {2}(const .*= )?use[A-Z]\w*(<.*>)?\(/.test(riga)) l.push(riga.trim());
  }
  return l;
}

it('nessun hook dopo un’uscita anticipata', () => {
  expect(tardivi('function A() {\n  if (!x) return null;\n  const [a, b] = useState(1);\n}')).toHaveLength(1);
  expect(tardivi('function A() {\n  if (!x) {\n    return null;\n  }\n  useEffect(() => {});\n}')).toHaveLength(1);
  expect(tardivi('function A() {\n  const [a, b] = useState(1);\n  if (!x) return null;\n}\nfunction B() {\n  useEffect(() => {});\n}')).toEqual([]);
  const qui = new URL('../src/', import.meta.url);
  const file = [...readdirSync(qui), ...readdirSync(new URL('components/', qui)).map((f) => `components/${f}`)].filter((f) => /\.tsx?$/.test(f));
  expect(file.length).toBeGreaterThan(40);
  expect(file.flatMap((f) => tardivi(readFileSync(new URL(f, qui), 'utf8')).map((r) => `${f}: ${r}`))).toEqual([]);
});
