import { useEffect, useMemo, useRef, useState } from 'react';
import { InterfaceSettings, SYSTEM_LOADOUTS, THEME_PRESETS } from '../theme';
import { playSound } from '../audio';
import { GAME_REGISTRY } from './games';

interface CommandPaletteProps {
  open: boolean;
  settings: InterfaceSettings;
  onClose: () => void;
  onSettingsChange: (patch: Partial<InterfaceSettings>) => void;
  onOpenShutdown: () => void;
}

interface Command {
  id: string;
  title: string;
  body: string;
  run: () => void;
}

const send = (name: string, detail?: unknown) => window.dispatchEvent(new CustomEvent(name, { detail }));

export default function CommandPalette({ open, ...props }: CommandPaletteProps) {
  // Mounted only while open, so every opening starts with an empty search.
  return open ? <PaletteWindow {...props} /> : null;
}

function PaletteWindow({ settings, onClose, onSettingsChange, onOpenShutdown }: Omit<CommandPaletteProps, 'open'>) {
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const [previousFocus] = useState(() => document.activeElement as HTMLElement | null);

  // Hand the keyboard back to where it was, unless the command moved it.
  useEffect(() => () => {
    if (document.activeElement === document.body) previousFocus?.focus();
  }, [previousFocus]);

  const commands = useMemo<Command[]>(() => [
    { id: 'shell', title: 'New shell tab', body: 'Ctrl+Shift+T', run: () => send('open-tab', 'shell') },
    { id: 'split-right', title: 'Split shell to the right', body: 'Ctrl+Shift+D', run: () => send('split-pane', 'row') },
    { id: 'split-down', title: 'Split shell downwards', body: 'Ctrl+Shift+S', run: () => send('split-pane', 'column') },
    { id: 'web', title: 'New web tab', body: 'text browser', run: () => send('open-tab', 'browser') },
    { id: 'settings', title: 'Open settings', body: 'style, layout, offline pack, games', run: () => send('open-tab', 'settings') },
    { id: 'setup', title: 'Open first-run setup', body: 'theme, typeface, layout and sound in one page', run: () => onSettingsChange({ firstRunComplete: false }) },
    {
      id: 'cinematic',
      title: `Turn cinematic mode ${settings.cinematicMode ? 'off' : 'on'}`,
      body: 'stronger contrast, quieter cursor',
      run: () => onSettingsChange({ cinematicMode: !settings.cinematicMode }),
    },
    {
      id: 'performance',
      title: `Turn performance mode ${settings.performanceMode ? 'off' : 'on'}`,
      body: 'no glow and no motion, for slow machines',
      run: () => onSettingsChange({ performanceMode: !settings.performanceMode }),
    },
    {
      id: 'sound',
      title: `Turn sound ${settings.audioEnabled ? 'off' : 'on'}`,
      body: 'interface sounds',
      run: () => onSettingsChange({ audioEnabled: !settings.audioEnabled }),
    },
    ...GAME_REGISTRY.map((game) => ({
      id: `game-${game.id}`,
      title: `Play ${game.name}`,
      body: game.description,
      run: () => send('open-game', game.id),
    })),
    ...SYSTEM_LOADOUTS.map((loadout) => ({
      id: `loadout-${loadout.id}`,
      title: `Loadout: ${loadout.label}`,
      body: loadout.description,
      run: () => onSettingsChange({ ...loadout.settings, customTheme: { ...settings.customTheme, enabled: false } }),
    })),
    ...THEME_PRESETS.map((theme) => ({
      id: `theme-${theme.id}`,
      title: `Theme: ${theme.label}`,
      body: 'colour scheme',
      run: () => onSettingsChange({ themeId: theme.id, customTheme: { ...settings.customTheme, enabled: false } }),
    })),
    { id: 'shutdown', title: 'Shut down', body: 'power-down screen', run: onOpenShutdown },
  ], [settings, onSettingsChange, onOpenShutdown]);

  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = commands.filter(({ title, body }) => {
    const text = `${title} ${body}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const current = Math.min(selected, matches.length - 1);

  useEffect(() => {
    listRef.current?.children[current]?.scrollIntoView({ block: 'nearest' });
  }, [current]);

  const run = (command: Command) => {
    playSound('granted', 0.1);
    onClose();
    command.run();
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === 'Escape') onClose();
    else if (event.key === 'Enter' && matches[current]) run(matches[current]);
    else if (step && matches.length) setSelected((current + step + matches.length) % matches.length);
    else return;
    event.preventDefault();
  };

  return (
    <div className="fixed inset-0 z-[9600] bg-[rgba(0,0,0,0.55)] flex items-start justify-center pt-[12vh]" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div role="dialog" aria-label="Command palette" className="w-[min(720px,88vw)] border border-muthur-primary bg-[var(--color-panel)] shadow-[0_0_28px_rgba(var(--color-r),var(--color-g),var(--color-b),0.2)]">
        <div className="border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.18)] px-3 py-2.5 flex items-center gap-3">
          <span className="text-muthur-primary text-xs tracking-widest">COMMAND</span>
          <input
            autoFocus
            value={query}
            onChange={(event) => { setQuery(event.target.value); setSelected(0); }}
            onKeyDown={onKeyDown}
            className="flex-1 bg-transparent outline-none text-muthur-secondary text-sm"
            placeholder="theme, game, offline, shut down..."
          />
          <span className="text-muthur-secondary opacity-55 text-[11px] tabular-nums">{matches.length ? `${current + 1}/${matches.length}` : 'NO MATCH'}</span>
        </div>
        <div ref={listRef} role="listbox" className="p-2 max-h-[56vh] overflow-y-auto scrollbar-thin">
          {matches.map((command, index) => (
            <button
              type="button"
              role="option"
              aria-selected={index === current}
              key={command.id}
              onMouseMove={() => setSelected(index)}
              onClick={() => run(command)}
              className={`w-full text-left flex items-baseline justify-between gap-4 border-l-2 px-3 py-1.5 ${
                index === current
                  ? 'border-muthur-primary bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)]'
                  : 'border-transparent'
              }`}
            >
              <span className="text-[13px] text-muthur-primary tracking-wide shrink-0">{command.title}</span>
              <span className="text-[11px] text-muthur-secondary opacity-60 truncate">{command.body}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
