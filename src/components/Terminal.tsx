import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import OperationsDeck from './OperationsDeck';
import SetupCard from './SetupCard';
import BrowserTab from './terminal/BrowserTab';
import GameTab from './terminal/GameTab';
import PaneDividers from './terminal/PaneDividers';
import { createTabStore } from './terminal/savedTabs';
import { openShell, type ShellHandle } from './terminal/shell';
import TabBar, { TabBarButton } from './terminal/TabBar';
import { playSound } from '../audio';
import { toQueuedCommand } from '../commandSafety';
import { foldersOf, tabsToOpen, type OpenTabs, type SavedShellTab, type SavedTab } from '../core/openTabs';
import {
  MAX_PANES, arrange, leaves, mapLeaves, neighbour, removePane, resizeSplit, splitPane, takesOver,
  type Direction, type Pane, type Rect, type Side,
} from '../core/panes';
import { useShortcuts } from '../hooks/useShortcuts';
import type { InterfaceSettings, LayoutPresetId } from '../theme';
import { GAME_REGISTRY, type GameId } from './games';

interface ShellTab {
  id: string;
  name: string;
  type: 'shell';
  /** Layout of the tab; its leaves are shell ids. */
  panes: Pane;
  /** The shell that has the keyboard while the tab is on screen. */
  activePane: string;
}

interface OpenShell {
  shell: ShellHandle;
  /** Where it was started, until it reports its folder. */
  folder: string;
  runsProgram: boolean;
}

type Session =
  | ShellTab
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

/** A pane is not split below this size, in pixels: about 20 columns, 5 rows. */
const MIN_PANE = { row: 170, column: 100 };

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
  const shellsRef = useRef(new Map<string, OpenShell>());
  // A held key repeats faster than a shell starts.
  const splittingRef = useRef(false);
  const webAddressesRef = useRef(new Map<string, string>());
  const [restored, setRestored] = useState(false);

  /** The folder a shell is in, or was started in until it reports one. */
  const folderOf = (id: string) => {
    const open = shellsRef.current.get(id);
    return open?.shell.cwd() || open?.folder || '';
  };

  const describeShellTab = (tab: ShellTab): SavedShellTab | null => {
    // Programs are not started again, so their panes are left out.
    let panes: Pane | null = tab.panes;
    for (const id of leaves(tab.panes)) if (panes && shellsRef.current.get(id)?.runsProgram) panes = removePane(panes, id);
    if (!panes) return null;
    const activePane = Math.max(0, leaves(panes).indexOf(tab.activePane));
    const folder = folderOf(leaves(panes)[activePane]);
    return typeof panes === 'string' ? { type: 'shell', folder } : { type: 'shell', folder, panes: mapLeaves(panes, folderOf), activePane };
  };

  const describeTabs = (): OpenTabs => {
    const kept = new Map<string, SavedTab>();
    for (const session of sessionsRef.current) {
      const saved = session.type === 'shell' ? describeShellTab(session)
        : session.type === 'browser' ? { type: 'web' as const, address: webAddressesRef.current.get(session.id) ?? '' }
        : null;
      if (saved) kept.set(session.id, saved);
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

  const updateShellTab = useCallback((id: string, change: (tab: ShellTab) => ShellTab) => {
    updateSessions(
      sessionsRef.current.map((session) => (session.id === id && session.type === 'shell' ? change(session) : session)),
      activeIdRef.current,
    );
  }, [updateSessions]);

  const activeTab = () => sessionsRef.current.find((session) => session.id === activeIdRef.current);
  const activeShell = () => {
    const tab = activeTab();
    return tab?.type === 'shell' ? shellsRef.current.get(tab.activePane)?.shell ?? null : null;
  };
  const tabOf = (shellId: string) =>
    sessionsRef.current.find((session): session is ShellTab => session.type === 'shell' && leaves(session.panes).includes(shellId));

  const endShell = (id: string) => {
    shellsRef.current.get(id)?.shell.dispose();
    shellsRef.current.delete(id);
  };

  const closeSession = useCallback((id: string) => {
    const current = sessionsRef.current;
    const position = current.findIndex((session) => session.id === id);
    if (position < 0) return;
    const closing = current[position];
    if (closing.type === 'shell') leaves(closing.panes).forEach(endShell);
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

  /** Closes one shell; its tab goes with the last one. */
  const closeShell = useCallback((id: string) => {
    const tab = tabOf(id);
    const panes = tab && removePane(tab.panes, id);
    if (!tab) return;
    if (!panes) {
      closeSession(tab.id);
      return;
    }
    const heir = takesOver(tab.panes, id) ?? leaves(panes)[0];
    endShell(id);
    updateShellTab(tab.id, (now) => ({ ...now, panes, activePane: now.activePane === id ? heir : now.activePane }));
  }, [closeSession, updateShellTab]);

  /** Starts a shell without showing it anywhere yet. Null when that failed. */
  const createShell = useCallback(async (folder: string, runsProgram = false, rect?: Rect): Promise<ShellHandle | null> => {
    const host = hostRef.current;
    if (!host) return null;
    const startedAt = Date.now();
    setStartError('');
    try {
      const shell: ShellHandle = await openShell(host, {
        onCwd: (cwd) => {
          tabStore.changed();
          if (activeShell()?.id === shell.id) window.dispatchEvent(new CustomEvent('cwd-change', { detail: cwd }));
        },
        onExit: (code) => {
          const replace = () => {
            closeShell(shell.id);
            // Leaving the last shell gives a new one instead of no terminal.
            const { current } = sessionsRef;
            if (current.length && !current.some((session) => session.type === 'shell')) void startShell();
          };
          if (runsProgram || Date.now() - startedAt > FAILED_START_MS) replace();
          // Restarting at once would loop forever on a broken shell setup.
          else shell.offerRestart(`[Shell ended with code ${code}. Press Enter to start a new one]`, replace);
        },
        onFocus: () => {
          const tab = tabOf(shell.id);
          if (tab && tab.activePane !== shell.id) updateShellTab(tab.id, (now) => ({ ...now, activePane: shell.id }));
        },
      }, { folder, rect });
      shellsRef.current.set(shell.id, { shell, folder, runsProgram });
      return shell;
    } catch (error) {
      console.error('Failed to start a shell:', error);
      setStartError(String(error));
      playSound('error', 0.12);
      return null;
    }
  }, [closeShell, tabStore, updateShellTab]);

  /** Opens a tab with the shells of a saved one: same layout, same folders. */
  const openShellTab = useCallback(async (saved: SavedShellTab, { command, title, background }: ShellOptions = {}) => {
    const folders = foldersOf(saved);
    const place = (index: number) => `#${index}`;
    let panes: Pane | null = mapLeaves(saved.panes ?? saved.folder, (_, index) => place(index));
    let activePane = place(saved.activePane ?? 0);
    const opened: ShellHandle[] = [];
    for (const [index, folder] of folders.entries()) {
      if (!panes) break;
      const shell = await createShell(folder, Boolean(command), arrange(panes).rects.get(place(index)));
      if (!shell) {
        panes = removePane(panes, place(index));
        continue;
      }
      opened.push(shell);
      panes = mapLeaves(panes, (leaf) => (leaf === place(index) ? shell.id : leaf));
      if (activePane === place(index)) activePane = shell.id;
    }
    if (!panes) return;
    if (!shellsRef.current.has(activePane)) [activePane] = leaves(panes);

    const number = ++tabNumber.current;
    addSession({ id: `shells-${number}`, name: title ?? `TERM-${number}`, type: 'shell', panes, activePane }, background);
    try {
      for (const shell of opened) await shell.start();
      if (command) await invoke('write_to_terminal', { sessionId: opened[0].id, data: `exec ${command}\r` });
    } catch (error) {
      console.error('Failed to use a shell:', error);
      playSound('error', 0.12);
    }
  }, [addSession, createShell]);

  // `command` replaces the shell, so the tab closes when the program does.
  // Without a folder, a new tab opens where the current one is.
  const startShell = useCallback(({ folder = folderOf(activeShell()?.id ?? ''), ...options }: ShellOptions = {}) =>
    openShellTab({ type: 'shell', folder }, options), [openShellTab]);

  const splitShell = useCallback(async (direction: Direction) => {
    const tab = activeTab();
    const current = activeShell();
    if (tab?.type !== 'shell' || !current || splittingRef.current) return;
    const { width, height } = current.element.getBoundingClientRect();
    const half = direction === 'row' ? width / 2 : height / 2;
    if (half < MIN_PANE[direction] || leaves(tab.panes).length >= MAX_PANES) {
      playSound('denied', 0.12);
      return;
    }
    const preview = splitPane(tab.panes, current.id, 'new', direction);
    splittingRef.current = true;
    const shell = await createShell(folderOf(current.id), false, arrange(preview).rects.get('new'));
    splittingRef.current = false;
    if (!shell) return;
    // The pane or the whole tab may have been closed in the meantime.
    const now = tabOf(current.id);
    if (!now) {
      endShell(shell.id);
      return;
    }
    updateShellTab(now.id, () => ({ ...now, panes: splitPane(now.panes, current.id, shell.id, direction), activePane: shell.id }));
    playSound('panels', 0.08);
    await shell.start().catch((error) => console.error('Failed to use a shell:', error));
  }, [createShell, updateShellTab]);

  const movePane = (side: Side) => {
    const tab = activeTab();
    const next = tab?.type === 'shell' && neighbour(tab.panes, tab.activePane, side);
    if (tab && next) updateShellTab(tab.id, (now) => ({ ...now, activePane: next }));
  };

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
        if (tab.type === 'shell') await openShellTab(tab, { background });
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
      [...shellsRef.current.keys()].forEach(endShell);
      sessionsRef.current = [];
    };
    // Only at start: changing the setting later must not reopen anything.
  }, [openShellTab, addBrowser, updateSessions, tabStore]);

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
      const { rects } = arrange(session.panes);
      for (const [id, rect] of rects) {
        const shell = shellsRef.current.get(id)?.shell;
        if (session.id !== activeId) {
          shell?.hide();
          continue;
        }
        shell?.place(rect);
        shell?.mark(rects.size < 2 ? null : id === session.activePane ? 'active' : 'other');
        shell?.show();
      }
    }
    const shell = activeShell();
    shell?.focus();
    if (shell?.cwd()) window.dispatchEvent(new CustomEvent('cwd-change', { detail: shell.cwd() }));
  }, [sessions, activeId]);

  useEffect(() => {
    const listeners: Array<[string, (event: Event) => void]> = [
      ['muthur-theme-change', () => {
        shellsRef.current.forEach(({ shell }) => shell.applyTheme());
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
      ['split-pane', (event) => void splitShell((event as CustomEvent).detail === 'column' ? 'column' : 'row')],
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
        const current = activeTab();
        const target = current?.type === 'shell' ? current : sessionsRef.current.find((session) => session.type === 'shell');
        if (!command || target?.type !== 'shell') return;
        switchTo(target.id);
        void invoke('write_to_terminal', { sessionId: target.activePane, data: command }).catch(() => {});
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
  }, [addSession, openBrowser, openSettings, splitShell, startShell, switchTo]);

  const cycle = (offset: number) => {
    const list = sessionsRef.current;
    const position = list.findIndex((session) => session.id === activeIdRef.current);
    const next = list[(position + offset + list.length) % list.length];
    if (next) switchTo(next.id);
  };

  useShortcuts({
    'new-shell': () => void startShell(),
    'close-tab': () => {
      const tab = activeTab();
      if (tab?.type === 'shell') closeShell(tab.activePane);
      else if (tab) closeSession(tab.id);
    },
    'split-right': () => void splitShell('row'),
    'split-down': () => void splitShell('column'),
    'pane-left': () => movePane('left'),
    'pane-right': () => movePane('right'),
    'pane-up': () => movePane('up'),
    'pane-down': () => movePane('down'),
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

  const shownTab = sessions.find((session) => session.id === activeId);

  return (
    <div className="h-full flex flex-col">
      <TabBar
        tabs={sessions}
        activeId={activeId}
        canSplit={shownTab?.type === 'shell'}
        onSelect={switchTo}
        onClose={closeSession}
        onSplit={(direction) => void splitShell(direction)}
        onNewShell={() => void startShell()}
        onNewWeb={() => openBrowser()}
        onSettings={openSettings}
      />

      <div className="flex-1 min-h-0 relative overflow-hidden">
        <div ref={hostRef} className="absolute inset-0" />
        {shownTab?.type === 'shell' && (
          <PaneDividers
            panes={shownTab.panes}
            onResize={(path, ratio) => updateShellTab(shownTab.id, (now) => ({ ...now, panes: resizeSplit(now.panes, path, ratio) }))}
          />
        )}
        {startError && !sessions.length && (
          <div role="alert" className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-6 text-center font-mono text-sm">
            <span className="status-danger tracking-widest">THE SHELL COULD NOT START</span>
            <span className="text-muthur-secondary max-w-[60ch] wrap-break-word">{startError}</span>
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
