import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import OperationsDeck from './OperationsDeck';
import SetupCard from './SetupCard';
import BrowserTab from './terminal/BrowserTab';
import GameTab from './terminal/GameTab';
import { createTabStore } from './terminal/savedTabs';
import { openShell, type ShellHandle } from './terminal/shell';
import { playSound } from '../audio';
import { toQueuedCommand } from '../commandSafety';
import { tabsToOpen, type OpenTabs, type SavedTab } from '../core/openTabs';
import { useShortcuts } from '../hooks/useShortcuts';
import type { InterfaceSettings, LayoutPresetId } from '../theme';
import { GAME_REGISTRY, type GameId } from './games';

type Session =
  | { id: string; name: string; type: 'shell'; shell: ShellHandle; folder: string; runsProgram: boolean }
  | { id: string; name: string; type: 'browser'; address?: string }
  | { id: string; name: string; type: 'settings' }
  | { id: string; name: string; type: 'game'; gameId: GameId };

interface ShellOptions {
  command?: string;
  title?: string;
  folder?: string;
  /** Opens the tab without switching to it. */
  background?: boolean;
}

/** A shell that ends sooner than this probably failed to start. */
const FAILED_START_MS = 1500;

interface TerminalProps {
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

function shellQuote(value: string) {
  return `'${value.replace(/'/g, `'\\''`)}'`;
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // Older WebKitGTK only copies from a selected field.
    const field = document.createElement('textarea');
    field.value = text;
    document.body.appendChild(field);
    field.select();
    document.execCommand('copy');
    field.remove();
  }
}

export default function Terminal({ settings, onSettingsChange, ...deck }: TerminalProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [startError, setStartError] = useState('');
  // Tab numbers only go up: numbering by tab count reuses a name after a close.
  const tabNumber = useRef(0);
  // Current values for listeners that outlive a render.
  const sessionsRef = useRef<Session[]>([]);
  const activeIdRef = useRef<string | null>(null);
  // Tabs in the order they were last looked at, to go back to on close.
  const visitedRef = useRef<string[]>([]);
  const webAddressesRef = useRef(new Map<string, string>());
  const [restored, setRestored] = useState(false);

  const describeTabs = (): OpenTabs => {
    const kept = new Map<string, SavedTab>();
    for (const session of sessionsRef.current) {
      if (session.type === 'shell' && !session.runsProgram) {
        kept.set(session.id, { type: 'shell', folder: session.shell.cwd() || session.folder });
      } else if (session.type === 'browser') {
        kept.set(session.id, { type: 'web', address: webAddressesRef.current.get(session.id) ?? '' });
      }
    }
    // Settings and games are not kept, so go back to the tab seen before them.
    const active = [...visitedRef.current].reverse().find((id) => kept.has(id));
    return { tabs: [...kept.values()], active: Math.max(0, [...kept.keys()].indexOf(active ?? '')) };
  };
  const [tabStore] = useState(() => createTabStore(describeTabs));

  const updateSessions = useCallback((next: Session[], active: string | null) => {
    visitedRef.current = [...visitedRef.current.filter((id) => id !== active), ...(active ? [active] : [])];
    sessionsRef.current = next;
    activeIdRef.current = active;
    setSessions(next);
    setActiveId(active);
  }, []);

  const addSession = useCallback((session: Session, background = false) => {
    updateSessions([...sessionsRef.current, session], background ? activeIdRef.current : session.id);
  }, [updateSessions]);

  const switchTo = useCallback((id: string) => {
    if (id === activeIdRef.current) return;
    playSound('folder', 0.1);
    updateSessions(sessionsRef.current, id);
  }, [updateSessions]);

  const activeShell = () => {
    const session = sessionsRef.current.find((item) => item.id === activeIdRef.current);
    return session?.type === 'shell' ? session.shell : null;
  };

  const closeSession = useCallback((id: string) => {
    const current = sessionsRef.current;
    const position = current.findIndex((session) => session.id === id);
    if (position < 0) return;
    const closing = current[position];
    if (closing.type === 'shell') closing.shell.dispose();
    webAddressesRef.current.delete(id);

    const remaining = current.filter((session) => session.id !== id);
    visitedRef.current = visitedRef.current.filter((visited) => visited !== id);
    // Tabs reopened at start may not have been looked at yet: then take the
    // neighbour.
    const next = visitedRef.current.at(-1) ?? remaining[Math.max(0, position - 1)]?.id ?? null;
    const active = activeIdRef.current === id ? next : activeIdRef.current;
    updateSessions(remaining, active);
    if (!remaining.length) void startShell();
  }, [updateSessions]);

  // `command` replaces the shell, so the tab closes when the program does.
  // Without a folder, a new tab opens where the current one is.
  const startShell = useCallback(async ({ command, title, folder = activeShell()?.cwd() ?? '', background }: ShellOptions = {}) => {
    const host = hostRef.current;
    if (!host) return;
    const startedAt = Date.now();
    setStartError('');
    try {
      const shell: ShellHandle = await openShell(host, {
        onCwd: (cwd) => {
          tabStore.changed();
          if (activeIdRef.current === shell.id) window.dispatchEvent(new CustomEvent('cwd-change', { detail: cwd }));
        },
        onExit: (code) => {
          const replace = () => {
            closeSession(shell.id);
            // Leaving the last shell gives a new one instead of no terminal.
            const { current } = sessionsRef;
            if (current.length && !current.some((session) => session.type === 'shell')) void startShell();
          };
          if (command || Date.now() - startedAt > FAILED_START_MS) replace();
          // Restarting at once would loop forever on a broken shell setup.
          else shell.offerRestart(`[Shell ended with code ${code}. Press Enter to start a new one]`, replace);
        },
      }, folder);
      const name = title ?? `TERM-${++tabNumber.current}`;
      addSession({ id: shell.id, name, type: 'shell', shell, folder, runsProgram: Boolean(command) }, background);
      await shell.start();
      if (command) await invoke('write_to_terminal', { sessionId: shell.id, data: `exec ${command}\r` });
    } catch (error) {
      console.error('Failed to start a shell:', error);
      setStartError(String(error));
      playSound('error', 0.12);
    }
  }, [addSession, closeSession, tabStore]);

  const addBrowser = useCallback((address?: string, background?: boolean) => {
    const name = `WEB-${++tabNumber.current}`;
    addSession({ id: `browser-${name}`, name, type: 'browser', address }, background);
  }, [addSession]);

  const openBrowser = useCallback((address?: string) => {
    addBrowser(address);
    playSound('scan', 0.08);
  }, [addBrowser]);

  const openSettings = useCallback(() => {
    const existing = sessionsRef.current.find((session) => session.type === 'settings');
    if (existing) {
      switchTo(existing.id);
      return;
    }
    addSession({ id: 'settings', name: 'SETTINGS', type: 'settings' });
    playSound('scan', 0.08);
  }, [addSession, switchTo]);

  const restoreTabs = settings.restoreTabs;
  useEffect(() => {
    let stopped = false;
    const openTabs = async () => {
      const info = await invoke<{ launchFolder: string | null }>('get_session_info').catch(() => null);
      if (stopped) return;
      const { tabs, active } = tabsToOpen(restoreTabs ? tabStore.begin() : null, info?.launchFolder ?? '');
      // One after the other keeps the order. Only the tab that was on screen
      // is shown, so the file manager does not visit every folder.
      for (const [index, tab] of tabs.entries()) {
        const background = index !== active;
        if (tab.type === 'shell') await startShell({ folder: tab.folder, background });
        else addBrowser(tab.address, background);
        if (stopped) return;
      }
      const [first] = sessionsRef.current;
      if (first && !activeIdRef.current) updateSessions(sessionsRef.current, first.id);
      setRestored(true);
      tabStore.ready();
    };
    void openTabs();
    return () => {
      stopped = true;
      tabStore.stop();
      sessionsRef.current.forEach((session) => session.type === 'shell' && session.shell.dispose());
      sessionsRef.current = [];
    };
    // Only at start: changing the setting later must not reopen anything.
  }, [startShell, addBrowser, updateSessions, tabStore]);

  useEffect(() => tabStore.setEnabled(restoreTabs), [restoreTabs, tabStore]);
  useEffect(() => tabStore.changed(), [sessions, activeId, tabStore]);

  // First boot, or "First-run setup" from the palette or settings.
  const hasShell = sessions.some((session) => session.type === 'shell');
  useEffect(() => {
    if (restored && hasShell && !settings.firstRunComplete) openSettings();
  }, [restored, hasShell, settings.firstRunComplete, openSettings]);

  const finishSetup = () => {
    onSettingsChange({ firstRunComplete: true });
    const shell = sessionsRef.current.find((session) => session.type === 'shell');
    if (shell) switchTo(shell.id);
  };

  // Shells are plain DOM nodes in the host. Show the active one and give it the
  // keyboard; before this ran after render, focus went to a hidden element.
  useLayoutEffect(() => {
    for (const session of sessions) {
      if (session.type !== 'shell') continue;
      if (session.id === activeId) {
        session.shell.show();
        session.shell.focus();
        const cwd = session.shell.cwd();
        if (cwd) window.dispatchEvent(new CustomEvent('cwd-change', { detail: cwd }));
      } else {
        session.shell.hide();
      }
    }
  }, [sessions, activeId]);

  useEffect(() => {
    const listeners: Array<[string, (event: Event) => void]> = [
      ['muthur-theme-change', () => {
        sessionsRef.current.forEach((session) => session.type === 'shell' && session.shell.applyTheme());
      }],
      ['virtual-key', (event) => {
        const shell = activeShell();
        const data = (event as CustomEvent).detail;
        if (shell && data) void invoke('write_to_terminal', { sessionId: shell.id, data }).catch(() => {});
      }],
      ['open-tab', (event) => {
        const type = (event as CustomEvent).detail;
        if (type === 'shell') void startShell();
        else if (type === 'browser') openBrowser();
        else openSettings();
      }],
      ['open-web', (event) => openBrowser((event as CustomEvent).detail)],
      ['open-file', async (event) => {
        const path = (event as CustomEvent).detail;
        if (typeof path !== 'string') return;
        const editor = await invoke<string>('detect_editor');
        const cut = path.lastIndexOf('/');
        await startShell({
          command: `${editor} -- ${shellQuote(path)}`,
          title: `EDIT:${path.slice(cut + 1)}`,
          // The file manager follows the active shell; stay where the file is.
          folder: path.slice(0, cut) || '/',
        });
      }],
      // The backend only types the cd when the shell is waiting for input.
      ['fs-cd', (event) => {
        const shell = activeShell();
        const path = (event as CustomEvent).detail;
        if (shell && path) void invoke('change_terminal_directory', { sessionId: shell.id, path }).catch(() => {});
      }],
      ['open-game', (event) => {
        const game = GAME_REGISTRY.find((item) => item.id === (event as CustomEvent).detail);
        if (!game) return;
        addSession({ id: `game-${game.id}-${Date.now()}`, name: game.name, type: 'game', gameId: game.id });
        playSound('game', 0.1);
      }],
      ['terminal-command', (event) => {
        const detail = (event as CustomEvent).detail;
        const command = toQueuedCommand(typeof detail === 'string' ? detail : detail?.command ?? '');
        const target = sessionsRef.current.find((session) => session.type === 'shell' && session.id === activeIdRef.current)
          ?? sessionsRef.current.find((session) => session.type === 'shell');
        if (!command || !target) return;
        switchTo(target.id);
        void invoke('write_to_terminal', { sessionId: target.id, data: command }).catch(() => {});
      }],
      // Clicking a panel must not take the keyboard away from the shell.
      ['mouseup', (event) => {
        const target = event.target as HTMLElement;
        if (target.closest?.('input, textarea, select') || window.getSelection()?.toString()) return;
        requestAnimationFrame(() => {
          const focused = document.activeElement;
          if (!focused?.matches('input, textarea:not(.xterm-helper-textarea), select')) activeShell()?.focus();
        });
      }],
    ];
    listeners.forEach(([name, handler]) => window.addEventListener(name, handler));
    return () => listeners.forEach(([name, handler]) => window.removeEventListener(name, handler));
  }, [addSession, openBrowser, openSettings, startShell, switchTo]);

  const cycle = (offset: number) => {
    const list = sessionsRef.current;
    const position = list.findIndex((session) => session.id === activeIdRef.current);
    const next = list[(position + offset + list.length) % list.length];
    if (next) switchTo(next.id);
  };

  useShortcuts({
    'new-shell': () => void startShell(),
    'close-tab': () => activeIdRef.current && closeSession(activeIdRef.current),
    'next-tab': () => cycle(1),
    'previous-tab': () => cycle(-1),
    copy: () => {
      const text = activeShell()?.selection() || window.getSelection()?.toString();
      if (!text) return;
      void copyText(text).then(() => activeShell()?.focus());
      playSound('info', 0.06);
    },
    paste: () => {
      const shell = activeShell();
      if (!shell) return;
      navigator.clipboard.readText().then(
        (text) => shell.paste(text),
        (error) => console.error('Paste failed:', error),
      );
    },
  });

  return (
    <div className="h-full flex flex-col">
      <div className="flex items-center px-2 py-1.5 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] shrink-0 gap-2 bg-[rgba(5,8,13,0.82)]">
        <div role="tablist" aria-label="Sessions" className="flex items-center pl-2 pr-2 min-w-0 overflow-x-auto scrollbar-none">
          {sessions.map((session) => (
            <div
              key={session.id}
              role="tab"
              aria-selected={activeId === session.id}
              className={`edex-tab font-mono ${activeId === session.id ? 'edex-tab-active' : ''}`}
            >
              <button type="button" onClick={() => switchTo(session.id)}>{session.name}</button>
              <button type="button" aria-label={`Close ${session.name}`} className="edex-tab-close" onClick={() => closeSession(session.id)}>
                x
              </button>
            </div>
          ))}
        </div>
        <div className="flex gap-1 ml-auto shrink-0">
          <TabBarButton label="+ SHELL" onClick={() => void startShell()} />
          <TabBarButton label="+ WEB" onClick={() => openBrowser()} />
          <TabBarButton label="+ SETTINGS" onClick={openSettings} />
        </div>
      </div>

      <div className="flex-1 min-h-0 relative overflow-hidden">
        <div ref={hostRef} className="absolute inset-0" />
        {startError && !sessions.length && (
          <div role="alert" className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-6 text-center font-mono text-sm">
            <span className="status-danger tracking-widest">THE SHELL COULD NOT START</span>
            <span className="text-muthur-secondary max-w-[60ch] break-words">{startError}</span>
            <TabBarButton label="TRY AGAIN" onClick={() => void startShell()} />
          </div>
        )}
        {/* Every tab stays mounted, so pages, games and forms keep their state. */}
        {sessions.map((session) => session.type !== 'shell' && (
          <div key={session.id} className={`absolute inset-0 ${session.id === activeId ? '' : 'hidden'}`}>
            {session.type === 'browser' && (
              <BrowserTab
                active={session.id === activeId}
                bookmarks={settings.bookmarks}
                address={session.address}
                onAddress={(url) => {
                  webAddressesRef.current.set(session.id, url);
                  tabStore.changed();
                }}
              />
            )}
            {session.type === 'game' && (
              <GameTab active={session.id === activeId} gameId={session.gameId} name={session.name} onClose={() => closeSession(session.id)} />
            )}
            {session.type === 'settings' && (settings.firstRunComplete
              ? <OperationsDeck settings={settings} onSettingsChange={onSettingsChange} {...deck} />
              : <SetupCard settings={settings} onSettingsChange={onSettingsChange} onComplete={finishSetup} />
            )}
          </div>
        ))}
      </div>
    </div>
  );
}

function TabBarButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="px-3 py-1.5 text-[11px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary hover:text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] transition-colors font-mono tracking-wider"
    >
      {label}
    </button>
  );
}
