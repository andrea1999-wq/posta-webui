import { readFileSync } from 'node:fs';
import path from 'node:path';
import { expect, it } from 'vitest';

it('lo spazio per i tasti del telefono si conta una volta sola, anche con Firefox su Android', () => {
  const css = readFileSync(path.join(import.meta.dirname, '../src/styles.css'), 'utf8');
  // One place only: whoever uses it goes through --sotto, which Firefox sets to zero in a tab.
  expect(css.match(/safe-area-inset-bottom/g)).toHaveLength(1);
  expect(css).toMatch(/@supports \(-moz-appearance: none\) \{\s*@media \(display-mode: browser\) \{\s*:root \{ --sotto: 0px; \}/);
});
