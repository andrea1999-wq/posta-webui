import { readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { describeRule } from '../src/sorting/components/StarRules';

describe('regole per le contrassegnate', () => {
  it('si leggono in una riga', () => {
    const conditions = [
      { in: 'subject', words: 'fattura' },
      { in: 'from', words: '@ditta.example' },
    ] as const;
    expect(describeRule({ all: true, conditions: [...conditions] })).toBe(
      'Oggetto: “fattura” e Mittente: “@ditta.example”',
    );
    expect(describeRule({ all: false, conditions: [...conditions, { in: 'any', words: 'urgente' }] })).toBe(
      'Oggetto: “fattura” oppure Mittente: “@ditta.example” oppure Oggetto o testo: “urgente”',
    );
  });
});
it('sul telefono, dove il messaggio occupa già tutto lo schermo, non c’è il pulsante per ingrandirlo', () => {
  const s = readFileSync(path.join(import.meta.dirname, '../src/writing/components/Composer.tsx'), 'utf8');
  expect(s).toMatch(/className="icon-btn desktop-only"\s+title=\{maximized/);
});
