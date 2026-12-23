import { useEffect, useRef } from 'react';
import { matchShortcut, type KeyContext, type ShortcutAction } from '../core/shortcuts';

function keyContext(): KeyContext {
  const shell = document.activeElement?.closest<HTMLElement>('.terminal-container');
  return {
    inTerminal: Boolean(shell),
    fullScreenProgram: shell?.dataset.fullScreen === 'true',
    splitView: Boolean(shell?.dataset.pane),
  };
}

/**
 * Runs the handler for each app shortcut. Listens in the capture phase: the
 * terminal stops key events it handles, so a normal listener never sees
 * Ctrl+Tab or F1 while a shell has the focus.
 */
export function useShortcuts(handlers: Partial<Record<ShortcutAction, () => void>>) {
  const latest = useRef(handlers);
  latest.current = handlers;

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const action = matchShortcut(event, keyContext());
      const run = action && latest.current[action];
      if (!run) return;
      event.preventDefault();
      event.stopPropagation();
      run();
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, []);
}
