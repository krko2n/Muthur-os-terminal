import { Terminal as XTerm } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { WebglAddon } from '@xterm/addon-webgl';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import '@xterm/xterm/css/xterm.css';
import { playSound } from '../../audio';
import { WHOLE_TAB, type Rect } from '../../core/panes';

export interface ShellHandle {
  id: string;
  element: HTMLDivElement;
  /** Releases the shell's output. The backend holds it until this is called. */
  start(): Promise<void>;
  /** Folder the shell is in, once it reported one. */
  cwd(): string;
  /** Moves the shell to its part of the tab. */
  place(rect: Rect): void;
  /** Marks the pane with the keyboard; null when the tab is not split. */
  mark(state: 'active' | 'other' | null): void;
  show(): void;
  hide(): void;
  focus(): void;
  applyTheme(): void;
  selection(): string;
  paste(text: string): void;
  /** Prints a notice and calls `restart` on the next Enter. */
  offerRestart(message: string, restart: () => void): void;
  dispose(): void;
}

export interface ShellEvents {
  onCwd(cwd: string): void;
  onExit(code: number): void;
  /** The user clicked into this shell or moved the keyboard there. */
  onFocus(): void;
}

interface RenderProfile {
  terminalWebgl: boolean;
}

function cssVar(name: string, fallback: string) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

function terminalAppearance() {
  const accent = cssVar('--color-accent', '#00ff41');
  const text = cssVar('--color-text', '#aacfd1');
  const danger = cssVar('--color-danger', '#ff3b53');
  const ok = cssVar('--color-ok', '#00ff41');
  const warn = cssVar('--color-warn', '#ffb13b');
  const rgb = ['r', 'g', 'b'].map((channel) => cssVar(`--color-${channel}`, '0')).join(', ');
  const fontSize = Number(cssVar('--terminal-font-size', '15'));
  const cursor = cssVar('--terminal-cursor-style', 'block');

  return {
    fontFamily: cssVar('--font-mono', '"Share Tech Mono", "Courier New", monospace'),
    fontSize: Number.isFinite(fontSize) ? fontSize : 15,
    cursorStyle: (cursor === 'underline' || cursor === 'bar' ? cursor : 'block') as 'block' | 'underline' | 'bar',
    theme: {
      // xterm 6 reads hex and rgb() only; the keyword 'transparent' comes out black.
      background: '#00000000',
      scrollbarSliderBackground: `rgba(${rgb}, 0.4)`,
      scrollbarSliderHoverBackground: accent,
      scrollbarSliderActiveBackground: accent,
      overviewRulerBorder: '#00000000',
      foreground: text,
      cursor: accent,
      cursorAccent: cssVar('--color-bg', '#05080d'),
      selectionBackground: `rgba(${rgb}, 0.35)`,
      black: '#000000',
      // Red, green and yellow mean something in terminal output (diffs, test
      // results), so they follow the status colours, not the theme accent.
      red: danger,
      green: ok,
      yellow: warn,
      blue: '#48a5ff',
      magenta: '#d96cff',
      cyan: '#48ddff',
      white: text,
      brightBlack: '#6b7680',
      brightRed: danger,
      brightGreen: ok,
      brightYellow: '#ffd36a',
      brightBlue: '#8ac8ff',
      brightMagenta: '#f0a4ff',
      brightCyan: '#98f0ff',
      brightWhite: '#ffffff',
    },
  };
}

async function useWebglRenderer(terminal: XTerm) {
  const profile = await invoke<RenderProfile>('get_render_profile').catch(() => null);
  if (!profile?.terminalWebgl) return;
  try {
    const webgl = new WebglAddon();
    webgl.onContextLoss(() => webgl.dispose());
    terminal.loadAddon(webgl);
  } catch {
    // Keep the default renderer.
  }
}

function placeElement(element: HTMLElement, rect: Rect) {
  for (const side of ['left', 'top', 'width', 'height'] as const) element.style[side] = `${rect[side] * 100}%`;
}

interface ShellPlace {
  folder?: string;
  /** Where the shell will be, so that it starts with the right size. */
  rect?: Rect;
}

/** Starts a shell inside `host`. Nothing is printed before `start()`. */
export async function openShell(host: HTMLElement, events: ShellEvents, { folder, rect = WHOLE_TAB }: ShellPlace = {}): Promise<ShellHandle> {
  const id = await invoke<string>('create_terminal_session', { cwd: folder ?? null });

  const terminal = new XTerm({
    ...terminalAppearance(),
    cursorBlink: true,
    allowTransparency: true,
    scrollback: 5000,
    // The width of the scrollbar (xterm names it after the ruler it can hold).
    overviewRuler: { width: 6 },
  });
  const fitAddon = new FitAddon();
  terminal.loadAddon(fitAddon);

  const element = document.createElement('div');
  element.className = 'terminal-container absolute';
  placeElement(element, rect);
  host.appendChild(element);
  terminal.open(element);
  await useWebglRenderer(terminal);

  let cwd = '';
  let exited = false;
  let restart: (() => void) | null = null;
  let sentSize = '';

  // A hidden element still measures as a few columns. Fitting to that would
  // squeeze the output of whatever runs in a background tab.
  const fit = () => {
    if (element.offsetParent === null || element.clientWidth === 0) return;
    fitAddon.fit();
    const size = `${terminal.cols}x${terminal.rows}`;
    if (size === sentSize || exited) return;
    sentSize = size;
    invoke('resize_terminal', { sessionId: id, cols: terminal.cols, rows: terminal.rows }).catch(() => {});
  };

  const send = (data: string) => {
    if (exited) {
      if (data.includes('\r')) restart?.();
      return;
    }
    invoke('write_to_terminal', { sessionId: id, data }).catch((error) => console.error('Write failed:', error));
  };

  let lastTick = 0;
  const unlisten = await Promise.all([
    listen<string>(`terminal-output-${id}`, ({ payload }) => {
      terminal.write(payload);
      const now = Date.now();
      if (now - lastTick > 50) {
        playSound('stdout', 0.03);
        lastTick = now;
      }
    }),
    listen<string>(`terminal-cwd-${id}`, ({ payload }) => {
      cwd = payload;
      events.onCwd(payload);
    }),
    listen<number>(`terminal-closed-${id}`, ({ payload }) => {
      exited = true;
      events.onExit(payload);
    }),
  ]);
  terminal.onData(send);
  // Lets shortcuts such as F1 stay with vim, htop or less while they run.
  terminal.buffer.onBufferChange((buffer) => {
    element.dataset.fullScreen = String(buffer.type === 'alternate');
  });

  element.addEventListener('focusin', () => events.onFocus());

  const resizeObserver = new ResizeObserver(fit);
  resizeObserver.observe(element);
  fit();

  return {
    id,
    element,
    start: () => invoke('attach_terminal_session', { sessionId: id }),
    cwd: () => cwd,
    place: (next) => placeElement(element, next),
    mark(state) {
      if (state) element.dataset.pane = state;
      else delete element.dataset.pane;
    },
    show() {
      element.style.display = '';
      fit();
    },
    hide() {
      // WebKitGTK keeps typing into a shell that is hidden right after it got
      // the focus, so let go of the keyboard first.
      terminal.blur();
      element.style.display = 'none';
    },
    focus: () => terminal.focus(),
    applyTheme() {
      Object.assign(terminal.options, terminalAppearance());
      fit();
    },
    selection: () => terminal.getSelection(),
    paste: (text) => terminal.paste(text),
    offerRestart(message, onEnter) {
      restart = onEnter;
      terminal.write(`\r\n\x1b[31m${message}\x1b[0m\r\n`);
    },
    dispose() {
      unlisten.forEach((stop) => stop());
      resizeObserver.disconnect();
      terminal.dispose();
      element.remove();
      if (!exited) invoke('close_terminal_session', { sessionId: id }).catch(() => {});
    },
  };
}
