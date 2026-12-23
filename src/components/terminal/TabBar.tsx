import type { Direction } from '../../core/panes';

interface TabBarProps {
  tabs: Array<{ id: string; name: string }>;
  activeId: string | null;
  /** The tab on screen holds shells. */
  canSplit: boolean;
  onSelect: (id: string) => void;
  onClose: (id: string) => void;
  onSplit: (direction: Direction) => void;
  onNewShell: () => void;
  onNewWeb: () => void;
  onSettings: () => void;
}

const BUTTON =
  'py-1.5 text-[11px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary hover:text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] transition-colors font-mono tracking-wider';

const SPLITS = [
  { direction: 'row', label: 'Split right', keys: 'Ctrl+Shift+D', line: 'M8 2.5v11' },
  { direction: 'column', label: 'Split down', keys: 'Ctrl+Shift+S', line: 'M1.5 8h13' },
] as const;

export default function TabBar({ tabs, activeId, canSplit, onSelect, onClose, onSplit, onNewShell, onNewWeb, onSettings }: TabBarProps) {
  return (
    <div className="flex items-center px-2 py-1.5 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] shrink-0 gap-2 bg-[rgba(5,8,13,0.82)]">
      <div role="tablist" aria-label="Sessions" className="flex items-center pl-2 pr-2 min-w-0 overflow-x-auto scrollbar-none">
        {tabs.map(({ id, name }) => (
          <div key={id} role="tab" aria-selected={activeId === id} className={`edex-tab font-mono ${activeId === id ? 'edex-tab-active' : ''}`}>
            <button type="button" onClick={() => onSelect(id)}>{name}</button>
            <button type="button" aria-label={`Close ${name}`} className="edex-tab-close" onClick={() => onClose(id)}>x</button>
          </div>
        ))}
      </div>
      <div className="flex gap-1 ml-auto shrink-0">
        {SPLITS.map(({ direction, label, keys, line }) => (
          <button
            key={direction}
            type="button"
            aria-label={label}
            title={`${label} (${keys})`}
            disabled={!canSplit}
            onClick={() => onSplit(direction)}
            className={`${BUTTON} px-2 disabled:opacity-30 disabled:pointer-events-none`}
          >
            <svg viewBox="0 0 16 16" width={14} height={14} fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true">
              <rect x="1.5" y="2.5" width="13" height="11" />
              <path d={line} />
            </svg>
          </button>
        ))}
        <TabBarButton label="+ SHELL" onClick={onNewShell} />
        <TabBarButton label="+ WEB" onClick={onNewWeb} />
        <TabBarButton label="+ SETTINGS" onClick={onSettings} />
      </div>
    </div>
  );
}

export function TabBarButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className={`${BUTTON} px-3`}>
      {label}
    </button>
  );
}
