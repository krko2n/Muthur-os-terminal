import { useEffect, useRef, useState } from 'react';
import { Terminal as XTerm } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { WebglAddon } from '@xterm/addon-webgl';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import '@xterm/xterm/css/xterm.css';
import NativeBrowserView from './NativeBrowserView';
import OperationsDeck from './OperationsDeck';
import SetupCard from './SetupCard';
import { playSound } from '../audio';
import { toQueuedCommand } from '../commandSafety';
import { Bookmark, DEFAULT_BOOKMARKS, InterfaceSettings, LayoutPresetId } from '../theme';
import { GameId, GAME_REGISTRY, SignalLock, SectorTactics, VoidCards } from './games';

interface TerminalSession {
  id: string;
  terminal: XTerm | null;
  fitAddon: FitAddon | null;
  name: string;
  type: 'shell' | 'browser' | 'settings' | 'game';
  gameId?: GameId;
  container?: HTMLDivElement;
  resizeObserver?: ResizeObserver;
  unlisteners?: UnlistenFn[];
  inputDisposable?: { dispose: () => void };
}

const DEFAULT_WEB_TARGET = 'muthur://manual';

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

interface RenderProfile {
  safeRender: boolean;
  terminalWebgl: boolean;
  reason: string;
}

function cssVar(name: string, fallback: string) {
  if (typeof window === 'undefined') return fallback;
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

function getTerminalFont() {
  return cssVar('--font-mono', '"Share Tech Mono", "Courier New", monospace');
}

function getTerminalFontSize() {
  const parsed = Number(cssVar('--terminal-font-size', '15'));
  return Number.isFinite(parsed) ? parsed : 15;
}

function getTerminalCursorStyle(): 'block' | 'underline' | 'bar' {
  const value = cssVar('--terminal-cursor-style', 'block');
  return value === 'underline' || value === 'bar' ? value : 'block';
}

function getTerminalTheme() {
  const accent = cssVar('--color-accent', '#00ff41');
  const text = cssVar('--color-text', '#aacfd1');
  const danger = cssVar('--color-danger', '#ff006e');

  return {
    background: 'transparent',
    foreground: text,
    cursor: accent,
    black: '#000000',
    red: danger,
    green: accent,
    yellow: '#ffb13b',
    blue: '#48ddff',
    magenta: '#d96cff',
    cyan: '#98ffd3',
    white: text,
    brightBlack: '#555555',
    brightRed: danger,
    brightGreen: accent,
    brightYellow: '#ffd36a',
    brightBlue: '#72e8ff',
    brightMagenta: '#f0a4ff',
    brightCyan: '#c2ffe8',
    brightWhite: '#ffffff',
  };
}

function shellQuote(value: string) {
  return `'${value.replace(/'/g, `'\\''`)}'`;
}

async function getRenderProfile(): Promise<RenderProfile> {
  try {
    return await invoke<RenderProfile>('get_render_profile');
  } catch {
    return {
      safeRender: true,
      terminalWebgl: false,
      reason: 'fallback safe render profile',
    };
  }
}

function loadTerminalWebglIfSafe(terminal: XTerm, profile: RenderProfile) {
  if (!profile.terminalWebgl) return;

  try {
    const webglAddon = new WebglAddon();
    webglAddon.onContextLoss(() => {
      webglAddon.dispose();
    });
    terminal.loadAddon(webglAddon);
  } catch {
    // Fall back to canvas renderer.
  }
}

export default function Terminal({
  settings,
  deckSplit,
  onDeckSplitChange,
  onLayoutPresetChange,
  onLayoutChange,
  onSettingsChange,
  onReplaceSettings,
  onOpenPalette,
  onOpenShutdown,
}: TerminalProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const sessionsRef = useRef<TerminalSession[]>([]);
  // Monotonic tab number: deriving it from the session count reuses numbers
  // after a tab closes and reads stale state inside async creators.
  const sessionCounterRef = useRef(0);
  const [sessions, setSessions] = useState<TerminalSession[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [browserInput, setBrowserInput] = useState('');
  const [bookmarks, setBookmarks] = useState<Bookmark[]>(DEFAULT_BOOKMARKS);
  const [gameFullscreen, setGameFullscreen] = useState(false);
  // First boot: once the first shell exists, open the SETTINGS tab with the setup card.
  const setupPendingRef = useRef(!settings.firstRunComplete);

  useEffect(() => {
    sessionsRef.current = sessions;
  }, [sessions]);

  useEffect(() => {
    createNewSession('shell');
    return () => {
      sessionsRef.current.forEach(session => disposeSession(session));
      sessionsRef.current = [];
    };
  }, []);

  useEffect(() => {
    const handleVirtualKey = (e: Event) => {
      const char = (e as CustomEvent).detail;
      const active = sessions.find(s => s.id === activeSessionId);
      if (active && active.type === 'shell' && char) {
        writeToTerminal(active.id, char);
      }
    };
    window.addEventListener('virtual-key', handleVirtualKey);
    return () => window.removeEventListener('virtual-key', handleVirtualKey);
  }, [sessions, activeSessionId]);

  useEffect(() => {
    const updateShellTheme = () => {
      const theme = getTerminalTheme();
      const fontFamily = getTerminalFont();
      const fontSize = getTerminalFontSize();
      const cursorStyle = getTerminalCursorStyle();
      sessions.forEach(session => {
        if (session.type === 'shell' && session.terminal) {
          session.terminal.options.theme = theme;
          session.terminal.options.fontFamily = fontFamily;
          session.terminal.options.fontSize = fontSize;
          session.terminal.options.cursorStyle = cursorStyle;
          session.fitAddon?.fit();
        }
      });
    };

    window.addEventListener('muthur-theme-change', updateShellTheme);
    return () => window.removeEventListener('muthur-theme-change', updateShellTheme);
  }, [sessions]);

  useEffect(() => {
    const handleSettings = (event: Event) => {
      const settings = (event as CustomEvent).detail;
      if (Array.isArray(settings?.bookmarks)) {
        setBookmarks(settings.bookmarks);
      }
    };
    window.addEventListener('muthur-settings-change', handleSettings);
    return () => window.removeEventListener('muthur-settings-change', handleSettings);
  }, []);

  // Open file in editor: creates new terminal tab and runs editor
  useEffect(() => {
    const handleOpenFile = async (e: Event) => {
      const filePath = (e as CustomEvent).detail;
      if (!filePath) return;
      if (!containerRef.current) return;

      try {
        const editor = await invoke('detect_editor') as string;
        const sessionId = await invoke('create_terminal_session') as string;
        const terminal = new XTerm({
          cursorBlink: true,
          cursorStyle: getTerminalCursorStyle(),
          fontSize: getTerminalFontSize(),
          fontFamily: getTerminalFont(),
          theme: getTerminalTheme(),
          allowTransparency: true,
          scrollback: 5000,
        });

        const fitAddon = new FitAddon();
        terminal.loadAddon(fitAddon);

        const renderProfile = await getRenderProfile();
        loadTerminalWebglIfSafe(terminal, renderProfile);

        const unlistenOutput = await listen(`terminal-output-${sessionId}`, (ev: any) => {
          terminal.write(ev.payload);
        });

        const unlistenClosed = await listen(`terminal-closed-${sessionId}`, () => {
          terminal.write('\r\n\x1b[31m[Session ended]\x1b[0m\r\n');
        });

        const inputDisposable = terminal.onData(async (data) => {
          await invoke('write_to_terminal', { sessionId, data });
        });

        const terminalContainer = document.createElement('div');
        terminalContainer.className = 'terminal-container';
        terminalContainer.style.width = '100%';
        terminalContainer.style.height = '100%';
        terminalContainer.style.display = 'none';
        containerRef.current.appendChild(terminalContainer);
        terminal.open(terminalContainer);
        fitAddon.fit();

        const resizeObserver = new ResizeObserver(() => {
          fitAddon.fit();
          const dims = fitAddon.proposeDimensions();
          if (dims) {
            invoke('resize_terminal', { sessionId, cols: dims.cols, rows: dims.rows }).catch(() => {});
          }
        });
        resizeObserver.observe(terminalContainer);

        const fileName = filePath.split('/').pop() || 'file';
        const sessionNum = ++sessionCounterRef.current;
        const newSession: TerminalSession = {
          id: sessionId,
          terminal,
          fitAddon,
          name: `EDIT-${sessionNum}:${fileName}`,
          type: 'shell',
          container: terminalContainer,
          resizeObserver,
          unlisteners: [unlistenOutput, unlistenClosed],
          inputDisposable,
        };

        setSessions(prev => [...prev, newSession]);
        setActiveSessionId(sessionId);

        // Show the new container, hide others
        const containers = containerRef.current.querySelectorAll('.terminal-container');
        containers.forEach(c => (c as HTMLElement).style.display = 'none');
        terminalContainer.style.display = 'block';
        terminal.focus();

        // Send the editor command after a brief delay for shell initialization
        setTimeout(() => {
          invoke('write_to_terminal', { sessionId, data: `${editor} -- ${shellQuote(filePath)}\n` });
        }, 300);
      } catch (err) {
        console.error('Failed to open file in editor:', err);
      }
    };
    window.addEventListener('open-file', handleOpenFile);
    return () => window.removeEventListener('open-file', handleOpenFile);
  }, []);

  // Sync filesystem cd with active terminal
  useEffect(() => {
    const handleFsCd = async (e: Event) => {
      const path = (e as CustomEvent).detail;
      if (!path) return;
      const active = sessions.find(s => s.id === activeSessionId && s.type === 'shell');
      if (active) {
        await invoke('write_to_terminal', { sessionId: active.id, data: `cd -- ${shellQuote(path)}\n` });
      }
    };
    window.addEventListener('fs-cd', handleFsCd);
    return () => window.removeEventListener('fs-cd', handleFsCd);
  }, [sessions, activeSessionId]);

  // Focus retention: refocus terminal when clicking non-input areas
  useEffect(() => {
    const refocus = (e: MouseEvent) => {
      const target = e.target as HTMLElement;
      if (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA') return;
      const active = sessions.find(s => s.id === activeSessionId);
      const terminal = active?.type === 'shell' ? active.terminal : null;
      if (terminal) {
        requestAnimationFrame(() => terminal.focus());
      }
    };
    document.addEventListener('mouseup', refocus);
    return () => document.removeEventListener('mouseup', refocus);
  }, [sessions, activeSessionId]);

  const writeToTerminal = async (sessionId: string, data: string) => {
    try {
      await invoke('write_to_terminal', { sessionId, data });
    } catch (e) {
      console.error('Write failed:', e);
    }
  };

  const openGame = (gameId: GameId) => {
    const gameDef = GAME_REGISTRY.find(g => g.id === gameId);
    if (!gameDef) return;
    const id = `game-${gameId}-${Date.now()}`;
    const gameSession: TerminalSession = {
      id,
      terminal: null,
      fitAddon: null,
      name: gameDef.name,
      type: 'game',
      gameId,
    };
    setSessions(prev => [...prev, gameSession]);
    setActiveSessionId(id);
    playSound('game', 0.1);
  };

  // Listen for game-open events from file explorer
  useEffect(() => {
    const handleOpenGame = (e: Event) => {
      const gameId = (e as CustomEvent).detail as GameId;
      if (gameId) openGame(gameId);
    };
    window.addEventListener('open-game', handleOpenGame);
    return () => window.removeEventListener('open-game', handleOpenGame);
  }, [sessions]);

  const openSettingsTab = () => {
    const existing = sessionsRef.current.find(session => session.type === 'settings');
    if (existing) {
      switchSession(existing.id);
      return;
    }
    const id = `settings-${Date.now()}`;
    const settingsSession: TerminalSession = {
      id,
      terminal: null,
      fitAddon: null,
      name: 'SETTINGS',
      type: 'settings',
    };
    // The shell that triggered first-boot setup may not be in sessionsRef yet.
    containerRef.current?.querySelectorAll<HTMLElement>('.terminal-container').forEach(el => {
      el.style.display = 'none';
    });
    setSessions(prev => [...prev, settingsSession]);
    setActiveSessionId(id);
    playSound('scan', 0.08);
  };

  const finishSetup = () => {
    onSettingsChange({ firstRunComplete: true });
    const shell = sessionsRef.current.find(session => session.type === 'shell');
    if (shell) switchSession(shell.id);
  };

  const createNewSession = async (type: 'shell' | 'browser' | 'settings') => {
    if (type === 'settings') {
      openSettingsTab();
      return;
    }

    if (type === 'browser') {
      const id = `browser-${Date.now()}`;
      const sessionNum = ++sessionCounterRef.current;
      const fakeSession: TerminalSession = {
        id,
        terminal: null,
        fitAddon: null,
        name: `WEB-${sessionNum}`,
        type: 'browser',
      };
      setSessions(prev => [...prev, fakeSession]);
      setActiveSessionId(id);
      setBrowserInput(prev => prev || DEFAULT_WEB_TARGET);
      playSound('scan', 0.08);
      return;
    }

    if (!containerRef.current) return;

    try {
      const terminal = new XTerm({
        cursorBlink: true,
        cursorStyle: getTerminalCursorStyle(),
        fontSize: getTerminalFontSize(),
        fontFamily: getTerminalFont(),
        theme: getTerminalTheme(),
        allowTransparency: true,
        scrollback: 5000,
      });

      const fitAddon = new FitAddon();
      terminal.loadAddon(fitAddon);

      const sessionId = await invoke('create_terminal_session') as string;

      // GPU-accelerated rendering (falls back to canvas if WebGL unavailable)
      const renderProfile = await getRenderProfile();
      loadTerminalWebglIfSafe(terminal, renderProfile);

      // OSC 7: CWD tracking from shell
      terminal.parser.registerOscHandler(7, (data: string) => {
        try {
          const url = new URL(data);
          const path = decodeURIComponent(url.pathname);
          if (path) {
            window.dispatchEvent(new CustomEvent('cwd-change', { detail: path }));
          }
        } catch {}
        return true;
      });

      let lastStdout = 0;
      const unlistenOutput = await listen(`terminal-output-${sessionId}`, (e: any) => {
        terminal.write(e.payload);
        const now = Date.now();
        if (now - lastStdout > 50) {
          playSound('stdout', 0.03);
          lastStdout = now;
        }
      });

      const unlistenClosed = await listen(`terminal-closed-${sessionId}`, () => {
        terminal.write('\r\n\x1b[31m[Session ended]\x1b[0m\r\n');
      });

      const inputDisposable = terminal.onData(async (data) => {
        await invoke('write_to_terminal', { sessionId, data });
      });

      const terminalContainer = document.createElement('div');
      terminalContainer.className = 'terminal-container';
      terminalContainer.style.width = '100%';
      terminalContainer.style.height = '100%';
      terminalContainer.style.display = 'none';

      containerRef.current.appendChild(terminalContainer);
      terminal.open(terminalContainer);
      fitAddon.fit();

      const resizeObserver = new ResizeObserver(() => {
        fitAddon.fit();
        const dims = fitAddon.proposeDimensions();
        if (dims) {
          invoke('resize_terminal', { sessionId: sessionId as string, cols: dims.cols, rows: dims.rows }).catch(console.error);
        }
      });
      resizeObserver.observe(terminalContainer);

      const sessionNum = ++sessionCounterRef.current;
      const newSession: TerminalSession = {
        id: sessionId,
        terminal,
        fitAddon,
        name: `TERM-${sessionNum}`,
        type: 'shell',
        container: terminalContainer,
        resizeObserver,
        unlisteners: [unlistenOutput, unlistenClosed],
        inputDisposable,
      };

      setSessions(prev => [...prev, newSession]);
      setActiveSessionId(sessionId);
      sessionsRef.current.forEach(session => {
        if (session.container) session.container.style.display = 'none';
      });
      terminalContainer.style.display = 'block';
      terminal.focus();
      if (setupPendingRef.current) {
        setupPendingRef.current = false;
        openSettingsTab();
      }
    } catch (error) {
      console.error('Failed to create terminal session:', error);
    }
  };

  const cleanupSession = async (sessionId: string) => {
    try {
      await invoke('close_terminal_session', { sessionId });
    } catch {}
  };

  const disposeSession = (session: TerminalSession, closeBackend = true) => {
    session.unlisteners?.forEach(unlisten => {
      try {
        unlisten();
      } catch {}
    });
    session.inputDisposable?.dispose();
    session.resizeObserver?.disconnect();
    session.terminal?.dispose();
    session.container?.remove();
    if (closeBackend && session.type === 'shell') {
      void cleanupSession(session.id);
    }
  };

  const showSessionContainer = (sessionId: string, sourceSessions = sessions) => {
    sourceSessions.forEach(session => {
      if (session.container) session.container.style.display = 'none';
    });

    const session = sourceSessions.find(s => s.id === sessionId);
    if (session?.type === 'shell' && session.container) {
      session.container.style.display = 'block';
      session.terminal?.focus();
    }
  };

  const switchSession = (sessionId: string) => {
    playSound('folder', 0.1);
    showSessionContainer(sessionId);
    setActiveSessionId(sessionId);
  };

  useEffect(() => {
    const handleTerminalCommand = (event: Event) => {
      const detail = (event as CustomEvent).detail;
      const raw = typeof detail === 'string' ? detail : detail?.command;
      const command = typeof raw === 'string' ? toQueuedCommand(raw) : null;
      if (!command) return;

      const activeShell = sessions.find(session => session.id === activeSessionId && session.type === 'shell');
      const targetShell = activeShell ?? sessions.find(session => session.type === 'shell');
      if (!targetShell) return;

      switchSession(targetShell.id);
      void writeToTerminal(targetShell.id, command);
    };

    window.addEventListener('terminal-command', handleTerminalCommand);
    return () => window.removeEventListener('terminal-command', handleTerminalCommand);
  }, [sessions, activeSessionId]);

  const closeSession = async (sessionId: string) => {
    const session = sessions.find(s => s.id === sessionId);
    if (!session) return;

    if (session.type === 'shell') {
      disposeSession(session);
    }

    const newSessions = sessions.filter(s => s.id !== sessionId);
    setSessions(newSessions);

    if (activeSessionId === sessionId && newSessions.length > 0) {
      showSessionContainer(newSessions[0].id, newSessions);
      setActiveSessionId(newSessions[0].id);
    } else if (newSessions.length === 0) {
      createNewSession('shell');
    }
  };

  const navigateBrowser = (url: string) => {
    let normalized = url.trim();
    if (!normalized) normalized = DEFAULT_WEB_TARGET;
    if (normalized.startsWith('muthur://')) {
      setBrowserInput(normalized);
      playSound('folder', 0.08);
      return;
    }
    if (!normalized.startsWith('http://') && !normalized.startsWith('https://')) {
      if (normalized.includes('.') && !normalized.includes(' ')) {
        normalized = 'https://' + normalized;
      } else {
        normalized = `https://lite.duckduckgo.com/lite/?q=${encodeURIComponent(normalized)}`;
      }
    }
    setBrowserInput(normalized);
    playSound('folder', 0.08);
  };

  // Keyboard shortcuts for tab management
  useEffect(() => {
    const handleShortcuts = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey) {
        switch (e.key.toLowerCase()) {
          case 't':
            e.preventDefault();
            createNewSession('shell');
            break;
          case 'w':
            e.preventDefault();
            if (activeSessionId) closeSession(activeSessionId);
            break;
        }
      }
      // Ctrl+Tab / Ctrl+Shift+Tab to cycle sessions
      if (e.ctrlKey && e.key === 'Tab') {
        e.preventDefault();
        const idx = sessions.findIndex(s => s.id === activeSessionId);
        const next = e.shiftKey
          ? (idx - 1 + sessions.length) % sessions.length
          : (idx + 1) % sessions.length;
        if (sessions[next]) switchSession(sessions[next].id);
      }
    };
    window.addEventListener('keydown', handleShortcuts);
    return () => window.removeEventListener('keydown', handleShortcuts);
  }, [sessions, activeSessionId]);

  const activeSession = sessions.find(s => s.id === activeSessionId);
  const isBrowser = activeSession?.type === 'browser';
  const isSettings = activeSession?.type === 'settings';
  const isGame = activeSession?.type === 'game';

  const renderGameContent = (gameId?: GameId) => {
    switch (gameId) {
      case 'signal-lock':
        return <SignalLock fullscreen />;
      case 'sector-tactics':
        return <SectorTactics fullscreen />;
      case 'void-cards':
        return <VoidCards fullscreen />;
      default:
        return null;
    }
  };

  // Fullscreen game overlay
  if (gameFullscreen && isGame) {
    return (
      <div className="fixed inset-0 z-[9999] bg-[rgba(2,4,8,0.98)] flex flex-col">
        <div className="flex items-center justify-between px-4 py-2 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] bg-[rgba(5,8,13,0.95)]">
          <span className="text-[12px] font-mono tracking-widest text-muthur-primary">{activeSession?.name}</span>
          <div className="flex gap-2">
            <button
              onClick={() => setGameFullscreen(false)}
              className="px-3 py-1 text-[10px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.3)] text-muthur-secondary hover:text-muthur-primary hover:border-muthur-primary transition-colors font-mono tracking-wider"
            >
              EXIT FULLSCREEN
            </button>
            <button
              onClick={() => { setGameFullscreen(false); closeSession(activeSession!.id); }}
              className="px-3 py-1 text-[10px] border border-[rgba(255,59,83,0.4)] text-muthur-accent hover:border-muthur-accent transition-colors font-mono tracking-wider"
            >
              CLOSE
            </button>
          </div>
        </div>
        <div className="flex-1 min-h-0 overflow-hidden">
          {renderGameContent(activeSession?.gameId)}
        </div>
      </div>
    );
  }

  return (
    <div className="h-full flex flex-col">
      <div className="flex items-center px-2 py-1.5 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] shrink-0 gap-1 bg-[rgba(5,8,13,0.82)]">
        <div role="tablist" aria-label="Sessions" className="flex items-center pl-2">
          {sessions.map(session => {
            const active = activeSessionId === session.id;
            const label = session.type === 'game' ? `[G] ${session.name}` : session.name;
            return (
              <div
                key={session.id}
                role="tab"
                aria-selected={active}
                className={`edex-tab font-mono ${active ? 'edex-tab-active' : ''}`}
              >
                <button type="button" onClick={() => switchSession(session.id)}>{label}</button>
                <button
                  type="button"
                  aria-label={`Close ${session.name}`}
                  className="edex-tab-close"
                  onClick={() => closeSession(session.id)}
                >
                  x
                </button>
              </div>
            );
          })}
        </div>
        <div className="flex gap-1 ml-auto">
          <button
            onClick={() => createNewSession('shell')}
            className="px-3 py-1.5 text-[10px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] transition-colors font-mono tracking-wider"
          >
            + SHELL
          </button>
          <button
            onClick={() => createNewSession('browser')}
            className="px-3 py-1.5 text-[10px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] transition-colors font-mono tracking-wider"
          >
            + WEB
          </button>
          <button
            onClick={() => createNewSession('settings')}
            className="px-3 py-1.5 text-[10px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] transition-colors font-mono tracking-wider"
          >
            + SETTINGS
          </button>
        </div>
      </div>

      {/* Content */}
      {isGame ? (
        <div className="flex-1 min-h-0 overflow-hidden flex flex-col">
          <div className="flex items-center justify-end px-3 py-1 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] shrink-0 bg-[rgba(5,8,13,0.9)]">
            <button
              onClick={() => setGameFullscreen(true)}
              className="px-3 py-1 text-[10px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary hover:text-muthur-primary hover:border-muthur-primary transition-colors font-mono tracking-wider"
            >
              FULLSCREEN
            </button>
          </div>
          <div className="flex-1 min-h-0 overflow-hidden">
            {renderGameContent(activeSession?.gameId)}
          </div>
        </div>
      ) : isSettings && !settings.firstRunComplete ? (
        <div className="flex-1 min-h-0 overflow-hidden">
          <SetupCard settings={settings} onSettingsChange={onSettingsChange} onComplete={finishSetup} />
        </div>
      ) : isSettings ? (
        <div className="flex-1 min-h-0 overflow-hidden">
          <OperationsDeck
            settings={settings}
            deckSplit={deckSplit}
            onDeckSplitChange={onDeckSplitChange}
            onLayoutPresetChange={onLayoutPresetChange}
            onLayoutChange={onLayoutChange}
            onSettingsChange={onSettingsChange}
            onReplaceSettings={onReplaceSettings}
            onOpenPalette={onOpenPalette}
            onOpenShutdown={onOpenShutdown}
          />
        </div>
      ) : isBrowser ? (
        <div className="flex-1 flex flex-col overflow-hidden min-h-0">
          {/* URL bar - fixed height, always visible */}
          <div className="flex gap-2 px-3 py-2 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] shrink-0 relative z-10 bg-[rgba(5,8,13,0.95)]">
            <input
              type="text"
              value={browserInput}
              onChange={(e) => setBrowserInput(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && navigateBrowser(browserInput)}
              placeholder="URL or search..."
              className="flex-1 bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.03)] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] rounded-sm px-3 py-1.5 text-sm text-muthur-primary font-mono focus:outline-none focus:border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.6)] focus:shadow-[0_0_6px_rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] placeholder:text-[rgba(var(--color-r),var(--color-g),var(--color-b),0.3)]"
            />
            <button
              onClick={() => navigateBrowser(browserInput)}
              className="px-4 py-1.5 text-sm border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.3)] text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] rounded-sm font-mono tracking-wider"
            >
              GO
            </button>
          </div>
          <div className="flex gap-1 px-3 py-1 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] shrink-0 overflow-x-auto scrollbar-thin">
            {bookmarks.slice(0, 8).map(bookmark => (
              <button
                key={bookmark.id}
                onClick={() => navigateBrowser(bookmark.url)}
                className="shrink-0 px-2 py-0.5 text-[10px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.16)] text-muthur-secondary opacity-60 hover:opacity-100 hover:border-muthur-primary tracking-wider"
                title={bookmark.url}
              >
                {bookmark.label}
              </button>
            ))}
          </div>
          {/* Structured browser content */}
          <NativeBrowserView url={browserInput} onNavigate={navigateBrowser} />
        </div>
      ) : null}
      {/* Shell terminals are attached to this node by hand, so it must never be
          reused for another tab's content: keep it mounted and only hide it. */}
      <div ref={containerRef} className={`flex-1 overflow-hidden ${isGame || isSettings || isBrowser ? 'hidden' : ''}`} />
    </div>
  );
}
