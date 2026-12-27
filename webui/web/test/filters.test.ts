import { describe, expect, it } from 'vitest';
import { con, conPersona, recentiPer, senza, staScrivendo, valoreDi } from '../src/filters';

describe('filtri della ricerca', () => {
  it('li riconosce nelle tre lingue, con o senza spazio', () => {
    for (const q of ['da:anna@example.com', 'da: anna@example.com', 'FROM: anna@example.com', 'fattura von:anna@example.com luce']) expect(valoreDi(q, 'da')).toBe('anna@example.com');
    for (const q of ['oggetto:"due parole"', 'subject: "due parole"', 'betreff:"due parole"']) expect(valoreDi(q, 'oggetto')).toBe('due parole');
    for (const q of ['ha:allegato', 'has:attachment', 'hat:anhang']) expect(valoreDi(q, 'allegati')).not.toBeNull();
    for (const q of ['è:nonletto', 'is:unread', 'ist:ungelesen']) expect(valoreDi(q, 'nonletti')).not.toBeNull();
    expect(valoreDi('è:nonletto', 'stella')).toBeNull();
    for (const q of ['Re: ciao', 'agenda:x', 'https://example.com', 'da:']) expect(valoreDi(q, 'da')).toBeNull();
  });
  it('i tasti li mettono e li tolgono senza toccare il resto', () => {
    expect(con('fattura', 'da', 'it')).toBe('fattura da:');
    expect(con('fattura from:x', 'da', 'de', 'y@example.com')).toBe('fattura von:y@example.com');
    expect(con('', 'oggetto', 'en', 'due parole')).toBe('subject:"due parole"');
    expect(senza('fattura is:unread luce', 'nonletti')).toBe('fattura luce');
    expect(senza('oggetto: "due parole" luce', 'oggetto')).toBe('luce');
  });
  it('dopo "da:" si suggeriscono le persone, e chi si sceglie completa il filtro', () => {
    expect(staScrivendo('fattura da: pep')).toEqual({ testo: 'pep', persona: true });
    expect(staScrivendo('pep')).toEqual({ testo: 'pep', persona: false });
    expect(conPersona('fattura to:pep', 'peppino@example.com')).toBe('fattura to:peppino@example.com');
    expect(conPersona('pep', 'peppino@example.com')).toBe('peppino@example.com');
  });
  it('fra le recenti prima quelle che iniziano così, senza badare agli accenti', () => {
    const l = ['la città', 'Citta di mare', 'treno'];
    expect(recentiPer(l, 'citta', 5)).toEqual(['Citta di mare', 'la città']);
    expect(recentiPer(l, '', 5)).toEqual(l);
    expect(recentiPer(l, 'treno', 5)).toEqual([]);
  });
});
