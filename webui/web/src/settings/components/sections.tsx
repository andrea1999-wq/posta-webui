import {
  ArrowDownUp,
  Bell,
  Bot,
  CalendarDays,
  Funnel,
  KeyRound,
  List,
  MailOpen,
  MessageSquareText,
  Palette,
  PenLine,
  ShieldCheck,
  Signature,
  Users,
} from 'lucide-react';
import { type ReactNode } from 'react';
import { tr } from '../../core/language';
import { type Theme } from '../../appearance/themes';

export type Tab =
  | 'aspetto'
  | 'elenco'
  | 'lettura'
  | 'scrittura'
  | 'firme'
  | 'risposte'
  | 'filtri'
  | 'notifiche'
  | 'calendario'
  | 'sicurezza'
  | 'trasferimenti'
  | 'assistenti'
  | 'utenti'
  | 'accessi';
/** Each section has its own colour, the same in the Android and PC apps. `gap`: a gap in the menu before it. */
export const SECTIONS: { id: Tab; name: string; description: string; color: string; icon: ReactNode; gap?: boolean }[] =
  [
    {
      id: 'aspetto',
      name: tr`Aspetto`,
      description: tr`Tema, colore, dimensioni e lingua`,
      color: '#8b5cf6',
      icon: <Palette size={17} />,
    },
    {
      id: 'elenco',
      name: tr`Elenco`,
      description: tr`Come si vedono i messaggi e il menu`,
      color: '#2563eb',
      icon: <List size={17} />,
    },
    {
      id: 'lettura',
      name: tr`Lettura`,
      description: tr`Immagini, pixel e allegati di ciò che ricevi`,
      color: '#0e7f9c',
      icon: <MailOpen size={17} />,
      gap: true,
    },
    {
      id: 'scrittura',
      name: tr`Scrittura`,
      description: tr`Invio, pixel di lettura e file grandi`,
      color: '#c2570c',
      icon: <PenLine size={17} />,
    },
    {
      id: 'firme',
      name: tr`Firme`,
      description: tr`Con foto, colori e icone, per tutte le caselle o per una`,
      color: '#7e22ce',
      icon: <Signature size={17} />,
    },
    {
      id: 'risposte',
      name: tr`Risposte§pronte`,
      description: tr`Testi pronti, e la risposta automatica quando sei via`,
      color: '#4d7c0f',
      icon: <MessageSquareText size={17} />,
    },
    {
      id: 'filtri',
      name: tr`Filtri`,
      description: tr`Gruppi, categorie, contrassegni e spam`,
      color: '#15803d',
      icon: <Funnel size={17} />,
    },
    {
      id: 'notifiche',
      name: tr`Notifiche`,
      description: tr`Quando avvisarti della posta e che cosa mostrare`,
      color: '#dc2626',
      icon: <Bell size={17} />,
      gap: true,
    },
    {
      id: 'calendario',
      name: tr`Calendario`,
      description: tr`Notifiche degli appuntamenti, promemoria e inviti`,
      color: '#0f766e',
      icon: <CalendarDays size={17} />,
    },
    {
      id: 'sicurezza',
      name: tr`Sicurezza`,
      description: tr`Password, verifica in due passaggi e passkey`,
      color: '#4f46e5',
      icon: <ShieldCheck size={17} />,
    },
    {
      id: 'trasferimenti',
      name: tr`Esporta e importa`,
      description: tr`La posta di una casella e le impostazioni in un file, e viceversa`,
      color: '#0369a1',
      icon: <ArrowDownUp size={17} />,
    },
    {
      id: 'assistenti',
      name: tr`Assistenti`,
      description: tr`Chi può usare la tua posta al posto tuo`,
      color: '#be185d',
      icon: <Bot size={17} />,
      gap: true,
    },
    {
      id: 'utenti',
      name: tr`Utenti`,
      description: tr`Chi usa questo server, chi lo gestisce e quanto può usare`,
      color: '#a21caf',
      icon: <Users size={17} />,
    },
    {
      id: 'accessi',
      name: tr`Accessi e aggiornamenti`,
      description: tr`Versione del server, Google e Microsoft`,
      color: '#a16207',
      icon: <KeyRound size={17} />,
    },
  ];
/** Which way the pages move going from one section to another: like turning towards the one chosen. */
export const directionOf = (from: Tab, a: Tab): 'avanti' | 'indietro' =>
  SECTIONS.findIndex((x) => x.id === a) > SECTIONS.findIndex((x) => x.id === from) ? 'avanti' : 'indietro';

/** A picture of the page being left, which slides away while the new one comes in. */
export function slideAway(page: HTMLElement | null, direction: string) {
  if (!page?.parentElement || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const copy = page.cloneNode(true) as HTMLElement;
  copy.querySelectorAll('[id]').forEach((x) => x.removeAttribute('id'));
  const choices = page.querySelectorAll('select');
  copy.querySelectorAll('select').forEach((x, i) => (x.selectedIndex = choices[i]!.selectedIndex));
  copy.className = `dialog-body esce ${direction}`;
  copy.inert = true;
  copy.setAttribute('aria-hidden', 'true');
  page.parentElement.append(copy);
  copy.scrollTop = page.scrollTop;
  copy.addEventListener('animationend', (e) => e.target === copy && copy.remove());
  window.setTimeout(() => copy.remove(), 1000);
}
