import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { crc32, creaZip, nomeFile, nomeSicuro, nomiDiversi } from '../src/zip';

describe('nomi di cartelle e file', () => {
  it.each([
    ['Re: Fattura 12/2026: saldo?', 'Re - Fattura 12-2026 - saldo'],
    ['  ..offerta "speciale" <b>*  ', 'offerta speciale b'],
    ['a\r\nb\tc\u0000', 'a b c'],
    ['../../etc/passwd', '-..-etc-passwd'],
    ['CON', '_CON'],
    ['nul.txt', '_nul.txt'],
    ['Contratto', 'Contratto'],
    ['fine. . .', 'fine'],
    ['fattura\u202Efdp.exe', 'fatturafdp.exe'],
    ['Überweisung für Müller 🎉', 'Überweisung für Müller 🎉'],
    ['???', ''],
    ['', ''],
  ])('%j diventa %j', (da, a) => expect(nomeSicuro(da)).toBe(a));

  it('mai troppo lungo, mai un carattere a metà', () => {
    for (const s of ['x'.repeat(500), '🎉'.repeat(200), 'è'.repeat(300)]) {
      const n = nomeSicuro(s);
      expect(new TextEncoder().encode(n).length).toBeLessThanOrEqual(120);
      expect(n.length).toBeGreaterThan(20);
      expect(n.isWellFormed()).toBe(true);
    }
    expect(nomeFile(`${'x'.repeat(400)}.pdf`)).toMatch(/^x{100,}\.pdf$/);
    expect(nomeFile('a/b:c.PDF')).toBe('a-b-c.PDF');
  });

  it('due allegati con lo stesso nome restano due', () => {
    expect(nomiDiversi(['a.pdf', 'A.pdf', 'a.pdf', '', '??', 'LEGGIMI', 'leggimi'], 'allegato')).toEqual(['a.pdf', 'A (2).pdf', 'a (3).pdf', 'allegato', 'allegato (2)', 'LEGGIMI', 'leggimi (2)']);
  });
});

describe('ZIP', () => {
  it('conosce il controllo di sempre', () => expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926));
  it('un altro programma lo apre e trova la cartella con dentro i file', async () => {
    const dir = mkdtempSync(path.join(tmpdir(), 'posta-zip-'));
    try {
      const f = path.join(dir, 'a.zip');
      const grosso = new Uint8Array(300_000).map((_, i) => (i * 7) & 255);
      writeFileSync(f, new Uint8Array(await creaZip([{ nome: 'Città è/uno.txt', dati: new TextEncoder().encode('ciao') }, { nome: 'Città è/due.bin', dati: grosso }, { nome: 'Città è/vuoto', dati: new Uint8Array() }]).arrayBuffer()));
      const letto = execFileSync('python3', ['-I', '-c', 'import sys,zipfile,json,hashlib\nz=zipfile.ZipFile(sys.argv[1])\nassert z.testzip() is None\nprint(json.dumps({n:[len(z.read(n)),hashlib.sha256(z.read(n)).hexdigest()] for n in z.namelist()}))', f], { encoding: 'utf8' });
      const { createHash } = await import('node:crypto');
      const h = (b: Uint8Array) => createHash('sha256').update(b).digest('hex');
      expect(JSON.parse(letto)).toEqual({ 'Città è/uno.txt': [4, h(new TextEncoder().encode('ciao'))], 'Città è/due.bin': [300_000, h(grosso)], 'Città è/vuoto': [0, h(new Uint8Array())] });
      expect(readFileSync(f).subarray(0, 2).toString()).toBe('PK');
    } finally {
      rmSync(dir, { recursive: true });
    }
  });
});
