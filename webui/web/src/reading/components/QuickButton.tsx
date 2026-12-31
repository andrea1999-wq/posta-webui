import { useEffect, useRef, useState, type ReactNode } from 'react';

/** A button over the message: with its text beside where there is room; on phones small and round, and its name shows on hover and, with a finger, by keeping it pressed (which doesn't press it). */
export function QuickButton({
  name,
  text,
  icon,
  disabled,
  first,
  onClick,
}: {
  name: string;
  /** Beside the icon, except on phones. */ text: string;
  icon: ReactNode;
  disabled?: boolean;
  first?: boolean;
  onClick: () => void;
}) {
  const [said, setTold] = useState(false);
  const wait = useRef<ReturnType<typeof setTimeout>>(undefined);
  const long = useRef(false);
  useEffect(() => () => clearTimeout(wait.current), []);
  const leave = () => {
    clearTimeout(wait.current);
    if (long.current) wait.current = setTimeout(() => setTold(false), 900);
  };
  return (
    <button
      className={`rapido ${first ? 'primo' : ''}`}
      title={name}
      aria-label={name}
      disabled={disabled}
      onTouchStart={() => {
        clearTimeout(wait.current);
        long.current = false;
        setTold(false);
        wait.current = setTimeout(() => {
          long.current = true;
          setTold(true);
        }, 450);
      }}
      onTouchEnd={leave}
      onTouchCancel={leave}
      onContextMenu={(e) => long.current && e.preventDefault()}
      onClick={() => {
        if (long.current) long.current = false;
        else onClick();
      }}
    >
      {icon}
      <span className="rapido-testo">{text}</span>
      {said && <span className="rapido-nome">{name}</span>}
    </button>
  );
}
