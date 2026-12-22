import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { playSound } from '../audio';

type Action = 'poweroff' | 'reboot' | 'exit';

const COUNTDOWN_SECONDS = 5;

const ACTIONS: Array<{ id: Action; label: string; doing: string; body: string }> = [
  { id: 'poweroff', label: 'POWER OFF', doing: 'POWERING OFF', body: 'Shuts this machine down.' },
  { id: 'reboot', label: 'RESTART', doing: 'RESTARTING', body: 'Restarts this machine.' },
  { id: 'exit', label: 'LEAVE MUTHUR', doing: 'CLOSING MUTHUR', body: 'Closes the interface. The system keeps running.' },
];

/** Power menu with a countdown, so a wrong click can be taken back. */
export default function ShutdownScreen({ open, onCancel }: { open: boolean; onCancel: () => void }) {
  return open ? <PowerMenu onCancel={onCancel} /> : null;
}

function PowerMenu({ onCancel }: { onCancel: () => void }) {
  const [action, setAction] = useState<(typeof ACTIONS)[number] | null>(null);
  const [left, setLeft] = useState(COUNTDOWN_SECONDS);
  const [error, setError] = useState('');

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.stopPropagation();
      onCancel();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [onCancel]);

  useEffect(() => {
    if (!action) return;
    if (left === 0) {
      invoke('power_action', { action: action.id }).catch((reason) => {
        setError(String(reason));
        setAction(null);
        playSound('error', 0.12);
      });
      return;
    }
    playSound('switch', 0.08);
    const timer = window.setTimeout(() => setLeft(left - 1), 1000);
    return () => window.clearTimeout(timer);
  }, [action, left]);

  const start = (next: (typeof ACTIONS)[number]) => {
    setError('');
    setLeft(COUNTDOWN_SECONDS);
    setAction(next);
  };

  return (
    <div role="dialog" aria-label="Power" className="deck fixed inset-0 z-[9700] flex items-center justify-center" style={{ background: 'var(--color-bg)' }}>
      <div className="w-[min(46em,90vw)] flex flex-col gap-[1.2em] border border-muthur-primary p-[2em]">
        <h2 className="text-center text-[2em] font-display tracking-[0.2em] text-muthur-primary text-glow">
          {action ? action.doing : 'POWER'}
        </h2>
        {action ? (
          <>
            <p className="text-center text-[1.2em] text-muthur-secondary tabular-nums" aria-live="polite">
              {left > 0 ? `in ${left} second${left === 1 ? '' : 's'}` : 'now'}
            </p>
            <div className="h-[0.5em] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)]">
              <div className="h-full bg-muthur-primary transition-all duration-1000 ease-linear" style={{ width: `${((COUNTDOWN_SECONDS - left) / COUNTDOWN_SECONDS) * 100}%` }} />
            </div>
          </>
        ) : (
          <div className="grid gap-[0.6em]">
            {ACTIONS.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => start(item)}
                className="text-left px-[1em] py-[0.7em] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] hover:border-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)]"
              >
                <span className="block text-[1.1em] tracking-wider text-muthur-primary">{item.label}</span>
                <span className="text-[0.95em] text-muthur-secondary opacity-80">{item.body} Unsaved work is lost.</span>
              </button>
            ))}
          </div>
        )}
        {error && <p className="status-danger">{error}</p>}
        <button type="button" autoFocus onClick={onCancel} className="self-center px-[2em] py-[0.5em] border border-muthur-primary text-muthur-primary tracking-widest">
          CANCEL (ESC)
        </button>
      </div>
    </div>
  );
}
