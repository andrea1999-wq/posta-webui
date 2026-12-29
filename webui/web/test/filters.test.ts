import { describe, expect, it } from 'vitest';
import { caselleCon, con, conCasella, conPersona, recentiPer, senza, staScegliendo, staScrivendo, valoreDi } from '../src/list/filters';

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
  it('un filtro lasciato a metà lascia il posto al nuovo', () => {
    expect(con('fattura da:', 'da', 'it')).toBe('fattura da:');
    expect(con('fattura da: ', 'casella', 'it')).toBe('fattura casella:');
    expect(con('casella:', 'allegati', 'it')).toBe('ha:allegato');
    expect(con('da:anna', 'casella', 'en')).toBe('da:anna mailbox:');
  });
  it('la casella si sceglie fra le proprie, poi si continua a scrivere', () => {
    for (const q of ['casella:casa', 'mailbox: casa', 'fattura POSTFACH:casa luce', 'account:casa']) expect(valoreDi(q, 'casella')).toBe('casa');
    expect([staScegliendo('fattura casella:'), staScegliendo('casella: la'), staScegliendo('casella:lavoro '), staScegliendo('fattura')]).toEqual(['', 'la', null, null]);
    expect(conCasella('fattura casella:la', 'due@example.com')).toBe('fattura casella:due@example.com ');
    const l = [{ name: 'Città', email: 'uno@example.com' }, { name: 'Lavoro', email: 'due@example.com' }];
    expect([caselleCon(l, ''), caselleCon(l, 'citta'), caselleCon(l, 'DUE@')]).toEqual([l, [l[0]], [l[1]]]);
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
