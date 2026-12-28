import { Eye, EyeOff, Send } from 'lucide-react';
import { type ReactNode } from 'react';
import { type Scelta } from '../../core/dialogs';
import { tr } from '../../core/language';

export type Traccia = 'no' | 'nascosto' | 'avviso';

export const TRACCIA = (invia: boolean): Scelta<Traccia>[] => [
  { valore: 'no', testo: invia ? tr`No, invia e basta` : tr`No, senza pixel`, nota: tr`Nessun tracciamento.`, icona: invia ? <Send size={18} /> : <EyeOff size={18} /> },
  { valore: 'nascosto', testo: tr`Sì, nascosto`, nota: tr`Chi riceve non viene avvisato, ma può scoprirlo.`, icona: <EyeOff size={18} /> },
  { valore: 'avviso', testo: tr`Sì, con un avviso`, nota: tr`Una riga in fondo al messaggio lo dice a chi riceve.`, icona: <Eye size={18} /> },
];

export function Tool({ title, cmd, arg, children, onRun }: { title: string; cmd?: string; arg?: string; children: ReactNode; onRun?: () => void }) {
  return (
    <button
      type="button"
      className="icon-btn"
      title={title}
      onMouseDown={(e) => {
        e.preventDefault(); // keep the editor selection
        if (onRun) onRun();
        // execCommand is deprecated but remains the only dependency-free rich text primitive.
        else if (cmd) document.execCommand(cmd, false, arg);
      }}
    >
      {children}
    </button>
  );
}
