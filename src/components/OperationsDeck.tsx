import { useState, type ReactNode } from 'react';
import { playSound } from '../audio';
import type { InterfaceSettings, LayoutPresetId } from '../theme';
import GamesTab from './deck/GamesTab';
import LayoutTab from './deck/LayoutTab';
import NotesTab from './deck/NotesTab';
import OfflineTab from './deck/OfflineTab';
import StyleTab from './deck/StyleTab';
import SystemTab from './deck/SystemTab';
import { GameIcon, KeyboardIcon, LayoutIcon, PaletteIcon, StorageIcon, TerminalIcon } from './SystemIcons';

interface OperationsDeckProps {
  settings: InterfaceSettings;
  deckSplit: number;
  onDeckSplitChange: (value: number) => void;
  onLayoutPresetChange: (id: LayoutPresetId) => void;
  onLayoutChange: (patch: Partial<InterfaceSettings['layout']>) => void;
  onSettingsChange: (patch: Partial<InterfaceSettings>) => void;
  onReplaceSettings: (settings: InterfaceSettings) => void;
  onOpenPalette: () => void;
  onOpenShutdown: () => void;
}

const TABS = [
  { id: 'style', label: 'STYLE', icon: PaletteIcon },
  { id: 'layout', label: 'LAYOUT', icon: LayoutIcon },
  { id: 'system', label: 'SYSTEM', icon: TerminalIcon },
  { id: 'offline', label: 'OFFLINE', icon: StorageIcon },
  { id: 'games', label: 'GAMES', icon: GameIcon },
  { id: 'notes', label: 'NOTES + KEYS', icon: KeyboardIcon },
] as const;

type TabId = (typeof TABS)[number]['id'];

/** The settings tab. */
export default function OperationsDeck(props: OperationsDeckProps) {
  const [tab, setTab] = useState<TabId>('style');
  const content: Record<TabId, () => ReactNode> = {
    style: () => <StyleTab {...props} />,
    layout: () => <LayoutTab {...props} />,
    system: () => <SystemTab {...props} />,
    offline: () => <OfflineTab {...props} />,
    games: () => <GamesTab />,
    notes: () => <NotesTab {...props} />,
  };

  return (
    <div className="deck h-full flex flex-col min-w-0">
      <div role="tablist" aria-label="Settings" className="flex flex-wrap gap-[0.4em] px-[1em] py-[0.6em] border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] shrink-0">
        {TABS.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            onClick={() => {
              setTab(id);
              playSound('switch', 0.08);
            }}
            className={`flex items-center gap-[0.45em] px-[0.8em] py-[0.35em] text-[1em] tracking-wider border transition-colors ${
              tab === id
                ? 'bg-muthur-primary text-muthur-bg border-muthur-primary'
                : 'text-muthur-secondary border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.2)] opacity-80 hover:opacity-100 hover:border-muthur-primary'
            }`}
          >
            <Icon size={13} />
            {label}
          </button>
        ))}
      </div>
      <div role="tabpanel" className="flex-1 min-h-0 overflow-auto scrollbar-thin p-[1em]">{content[tab]()}</div>
    </div>
  );
}
