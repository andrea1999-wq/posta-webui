import { useEffect, useRef, useState, type ReactNode } from 'react';

/** A button over the message: with its text beside where there is room; on phones small and round, and its name shows on hover and, with a finger, by keeping it pressed (which doesn't press it). */
export function QuickButton({ nome, testo, icona, disabled, primo, onClick }: { nome: string; /** Beside the icon, except on phones. */ testo: string; icona: ReactNode; disabled?: boolean; primo?: boolean; onClick: () => void }) {
  const [detto, setDetto] = useState(false);
  const attesa = useRef<ReturnType<typeof setTimeout>>(undefined);
  const lungo = useRef(false);
  useEffect(() => () => clearTimeout(attesa.current), []);
  const lascia = () => {
    clearTimeout(attesa.current);
    if (lungo.current) attesa.current = setTimeout(() => setDetto(false), 900);
  };
  return (
    <button
      className={`rapido ${primo ? 'primo' : ''}`}
      title={nome}
      aria-label={nome}
      disabled={disabled}
      onTouchStart={() => {
        clearTimeout(attesa.current);
        lungo.current = false;
        setDetto(false);
        attesa.current = setTimeout(() => {
          lungo.current = true;
          setDetto(true);
        }, 450);
      }}
      onTouchEnd={lascia}
      onTouchCancel={lascia}
      onContextMenu={(e) => lungo.current && e.preventDefault()}
      onClick={() => {
        if (lungo.current) lungo.current = false;
        else onClick();
      }}
    >
      {icona}
      <span className="rapido-testo">{testo}</span>
      {detto && <span className="rapido-nome">{nome}</span>}
    </button>
  );
}
