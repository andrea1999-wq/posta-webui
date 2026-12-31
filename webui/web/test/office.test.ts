import { describe, expect, it } from 'vitest';
import type { OfficeSignature } from '../../shared/types';
import { settingsSection } from '../src/core/routing';
import { addresses, FRESH, peopleFrom, rows, summary } from '../src/signatures/office';

describe('signatures for everybody', () => {
  it('reads the addresses as they are typed', () => {
    expect(addresses(' @Example.com, anna@example.com;\nanna@example.com ')).toEqual([
      '@example.com',
      'anna@example.com',
    ]);
    expect(addresses(' ')).toEqual([]);
  });

  it('reads CSV files with any separator, quotes and new lines inside them', () => {
    expect(rows('\uFEFFa;b\r\n"x;1";"di ""prova"""\r\n\r\n')).toEqual([
      ['a', 'b'],
      ['x;1', 'di "prova"'],
    ]);
    expect(rows('a,b\n"due\nrighe",2')).toEqual([
      ['a', 'b'],
      ['due\nrighe', '2'],
    ]);
    expect(rows('a\tb\n1\t2')).toEqual([
      ['a', 'b'],
      ['1', '2'],
    ]);
  });

  it('takes people from the columns it knows, in three languages', () => {
    expect(
      peopleFrom('Anzeigename;E-Mail-Adresse;Abteilung;Boh\nAnna Rossi; Anna@Example.com ;Einkauf;x\nSenza;;;'),
    ).toEqual({
      'anna@example.com': { name: 'Anna Rossi', department: 'Einkauf' },
    });
    expect(peopleFrom('User principal name,Display name,Title,Mobile Phone\nbruno@example.com,Bruno,Sales,')).toEqual({
      'bruno@example.com': { name: 'Bruno', role: 'Sales' },
    });
    expect(peopleFrom('Nome,Ruolo\nAnna,Capo')).toBeNull();
  });

  it('says in one line when and for whom a signature is used', () => {
    const s: OfficeSignature = {
      ...FRESH,
      id: '1',
      name: 'Auguri',
      place: 'below',
      senders: ['@example.com'],
      towards: 'outside',
      kind: 'fresh',
    };
    expect(summary(s).split(' · ')).toHaveLength(4);
    expect(summary(s)).toContain('@example.com');
    expect(summary({ ...s, from: '2026-12-01', until: '2027-01-06' }).split(' · ')).toHaveLength(6);
  });

  it('opens the settings at the page the apps ask for, and no other', () => {
    expect(settingsSection('?settings=firme')).toBe('firme');
    expect(settingsSection('?settings=sicurezza')).toBe('sicurezza');
    expect(settingsSection('?settings=risposte')).toBe('risposte');
    expect(settingsSection('?settings=altro')).toBeNull();
    expect(settingsSection('')).toBeNull();
  });
});
