// Every keyboard shortcut of the desktop app, in one table. The key handlers,
// the settings screen and the built-in manual all read it.
// No React, no Tauri: covered by unit tests.

export type ShortcutAction =
  | 'new-shell'
  | 'close-tab'
  | 'next-tab'
  | 'previous-tab'
  | 'split-right'
  | 'split-down'
  | 'pane-left'
  | 'pane-right'
  | 'pane-up'
  | 'pane-down'
  | 'copy'
  | 'paste'
  | 'palette'
  | 'file-view'
  | 'privacy';

export interface Shortcut {
  action: ShortcutAction;
  keys: string;
  label: string;
}

export const SHORTCUTS: readonly Shortcut[] = [
  { action: 'palette', keys: 'F1', label: 'Command palette' },
  { action: 'new-shell', keys: 'Ctrl+Shift+T', label: 'New shell tab' },
  { action: 'close-tab', keys: 'Ctrl+Shift+W', label: 'Close pane or tab' },
  { action: 'next-tab', keys: 'Ctrl+Tab', label: 'Next tab' },
  { action: 'previous-tab', keys: 'Ctrl+Shift+Tab', label: 'Previous tab' },
  { action: 'split-right', keys: 'Ctrl+Shift+D', label: 'Split the shell to the right' },
  { action: 'split-down', keys: 'Ctrl+Shift+S', label: 'Split the shell downwards' },
  { action: 'pane-left', keys: 'Ctrl+Shift+Arrows', label: 'Move between split panes' },
  { action: 'copy', keys: 'Ctrl+Shift+C', label: 'Copy terminal selection' },
  { action: 'paste', keys: 'Ctrl+Shift+V', label: 'Paste into terminal' },
  { action: 'file-view', keys: 'Ctrl+Shift+L', label: 'File manager list / grid' },
  { action: 'privacy', keys: 'Ctrl+Shift+P', label: 'Hide typing on the keyboard panel' },
];

export interface KeyPress {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  /** Physical key. */
  code?: string;
}

export interface KeyContext {
  /** The keyboard focus is in a shell. */
  inTerminal: boolean;
  /** That shell is showing a full-screen program (vim, htop, less). */
  fullScreenProgram: boolean;
  /** That shell shares its tab with others. */
  splitView: boolean;
}

const CTRL_SHIFT_KEYS: Record<string, ShortcutAction> = {
  t: 'new-shell',
  w: 'close-tab',
  d: 'split-right',
  s: 'split-down',
  c: 'copy',
  v: 'paste',
  l: 'file-view',
  p: 'privacy',
  k: 'palette',
};

const PANE_KEYS: Record<string, ShortcutAction> = {
  ArrowLeft: 'pane-left',
  ArrowRight: 'pane-right',
  ArrowUp: 'pane-up',
  ArrowDown: 'pane-down',
};

/**
 * The app action for a key press, or null when it belongs to the program that
 * has the focus. Keys that shells and full-screen programs use themselves
 * (Ctrl+K, F1 in htop) are left to them; Ctrl+Shift+K always works.
 */
export function matchShortcut(press: KeyPress, context: KeyContext): ShortcutAction | null {
  if (press.altKey || press.metaKey) return null;
  const key = press.key.length === 1 ? press.key.toLowerCase() : press.key;

  // Shift+Tab is a key of its own on Linux (ISO_Left_Tab), and WebKitGTK does
  // not name it Tab.
  if (press.ctrlKey && (key === 'Tab' || press.code === 'Tab')) return press.shiftKey ? 'previous-tab' : 'next-tab';
  if (press.ctrlKey && press.shiftKey) {
    // Editors use these to select words, so they are only taken in a split.
    if (key in PANE_KEYS) return context.splitView ? PANE_KEYS[key] : null;
    return CTRL_SHIFT_KEYS[key] ?? null;
  }
  if (key === 'F1' && !press.ctrlKey && !press.shiftKey) return context.fullScreenProgram ? null : 'palette';
  if (press.ctrlKey && key === 'k') return context.inTerminal ? null : 'palette';
  return null;
}
