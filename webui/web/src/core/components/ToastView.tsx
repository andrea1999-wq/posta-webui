import type { Toast } from '../hooks';
import { Countdown } from '../../writing/components/Countdown';

/** A notice at the bottom, with up to two buttons: pressing either closes it. */
export function ToastView({ toast, onDismiss }: { toast: Toast; onDismiss: (id: number) => void }) {
  return (
    <div className={`toast ${toast.error ? 'error' : ''}`}>
      <span>
        {toast.leavesAt ? (
          <>
            <Countdown leavesAt={toast.leavesAt} />
            {toast.text && ` · ${toast.text}`}
          </>
        ) : (
          toast.text
        )}
      </span>
      {[toast.also, toast.action].map(
        (a) =>
          a && (
            <button
              key={a.label}
              onClick={() => {
                onDismiss(toast.id);
                a.run();
              }}
            >
              {a.label}
            </button>
          ),
      )}
    </div>
  );
}
