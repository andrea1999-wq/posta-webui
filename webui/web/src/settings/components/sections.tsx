import { ArrowDownUp, Bell, Bot, CalendarDays, Funnel, KeyRound, List, MailOpen, MessageSquareText, Palette, PenLine, ShieldCheck, Signature, Users } from 'lucide-react';
import { type ReactNode } from 'react';
import { tr } from '../../core/language';
import { type Tema } from '../../appearance/themes';

export type Tab = 'aspetto' | 'elenco' | 'lettura' | 'scrittura' | 'firme' | 'risposte' | 'filtri' | 'notifiche' | 'calendario' | 'sicurezza' | 'trasferimenti' | 'assistenti' | 'utenti' | 'accessi';
/** Each section has its own colour, the same in the Android and PC apps. `stacco`: a gap in the menu before it. */
export const SEZIONI: { id: Tab; nome: string; che: string; colore: string; icona: ReactNode; stacco?: boolean }[] = [
  { id: 'aspetto', nome: tr`Aspetto`, che: tr`Tema, colore, dimensioni e lingua`, colore: '#8b5cf6', icona: <Palette size={17} /> },
  { id: 'elenco', nome: tr`Elenco`, che: tr`Come si vedono i messaggi e il menu`, colore: '#2563eb', icona: <List size={17} /> },
  { id: 'lettura', nome: tr`Lettura`, che: tr`Immagini, pixel e allegati di ciò che ricevi`, colore: '#0e7f9c', icona: <MailOpen size={17} />, stacco: true },
  { id: 'scrittura', nome: tr`Scrittura`, che: tr`Invio, pixel di lettura e file grandi`, colore: '#c2570c', icona: <PenLine size={17} /> },
  { id: 'firme', nome: tr`Firme`, che: tr`Con foto, colori e icone, per tutte le caselle o per una`, colore: '#7e22ce', icona: <Signature size={17} /> },
  { id: 'risposte', nome: tr`Risposte§pronte`, che: tr`Testi pronti, e la risposta automatica quando sei via`, colore: '#4d7c0f', icona: <MessageSquareText size={17} /> },
  { id: 'filtri', nome: tr`Filtri`, che: tr`Gruppi, categorie, contrassegni e spam`, colore: '#15803d', icona: <Funnel size={17} /> },
  { id: 'notifiche', nome: tr`Notifiche`, che: tr`Quando avvisarti della posta e che cosa mostrare`, colore: '#dc2626', icona: <Bell size={17} />, stacco: true },
  { id: 'calendario', nome: tr`Calendario`, che: tr`Notifiche degli appuntamenti, promemoria e inviti`, colore: '#0f766e', icona: <CalendarDays size={17} /> },
  { id: 'sicurezza', nome: tr`Sicurezza`, che: tr`Password, verifica in due passaggi e passkey`, colore: '#4f46e5', icona: <ShieldCheck size={17} /> },
  { id: 'trasferimenti', nome: tr`Esporta e importa`, che: tr`La posta di una casella e le impostazioni in un file, e viceversa`, colore: '#0369a1', icona: <ArrowDownUp size={17} /> },
  { id: 'assistenti', nome: tr`Assistenti`, che: tr`Chi può usare la tua posta al posto tuo`, colore: '#be185d', icona: <Bot size={17} />, stacco: true },
  { id: 'utenti', nome: tr`Utenti`, che: tr`Chi usa questo server, chi lo gestisce e quanto può usare`, colore: '#a21caf', icona: <Users size={17} /> },
  { id: 'accessi', nome: tr`Accessi e aggiornamenti`, che: tr`Versione del server, Google e Microsoft`, colore: '#a16207', icona: <KeyRound size={17} /> },
];
/** Which way the pages move going from one section to another: like turning towards the one chosen. */
export const versoDi = (da: Tab, a: Tab): 'avanti' | 'indietro' => (SEZIONI.findIndex((x) => x.id === a) > SEZIONI.findIndex((x) => x.id === da) ? 'avanti' : 'indietro');

/** A picture of the page being left, which slides away while the new one comes in. */
export function scivolaVia(pagina: HTMLElement | null, verso: string) {
  if (!pagina?.parentElement || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const copia = pagina.cloneNode(true) as HTMLElement;
  copia.querySelectorAll('[id]').forEach((x) => x.removeAttribute('id'));
  const scelte = pagina.querySelectorAll('select');
  copia.querySelectorAll('select').forEach((x, i) => (x.selectedIndex = scelte[i]!.selectedIndex));
  copia.className = `dialog-body esce ${verso}`;
  copia.inert = true;
  copia.setAttribute('aria-hidden', 'true');
  pagina.parentElement.append(copia);
  copia.scrollTop = pagina.scrollTop;
  copia.addEventListener('animationend', (e) => e.target === copia && copia.remove());
  window.setTimeout(() => copia.remove(), 1000);
}
