const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { SHORTCUTS, matchShortcut } = loadTs('src/core/shortcuts.ts');

const elsewhere = { inTerminal: false, fullScreenProgram: false, splitView: false };
const atPrompt = { inTerminal: true, fullScreenProgram: false, splitView: false };
const inVim = { inTerminal: true, fullScreenProgram: true, splitView: false };
const inSplit = { inTerminal: true, fullScreenProgram: false, splitView: true };

function press(keys) {
  const parts = keys.split('+');
  const key = parts.pop().replace('Arrows', 'ArrowLeft');
  return {
    // Browsers report the upper-case letter while Shift is held.
    key: key.length === 1 && !parts.includes('Shift') ? key.toLowerCase() : key,
    ctrlKey: parts.includes('Ctrl'),
    shiftKey: parts.includes('Shift'),
    altKey: parts.includes('Alt'),
    metaKey: false,
  };
}

test('every documented shortcut triggers its action from the shell prompt', () => {
  for (const { keys, action } of SHORTCUTS) {
    assert.equal(matchShortcut(press(keys), inSplit), action, keys);
  }
});

test('keys that belong to the running program are left alone', () => {
  assert.equal(matchShortcut(press('F1'), inVim), null, 'F1 is help in htop and mc');
  assert.equal(matchShortcut(press('Ctrl+K'), atPrompt), null, 'Ctrl+K cuts the line in shells');
  assert.equal(matchShortcut(press('Ctrl+C'), atPrompt), null, 'Ctrl+C interrupts');
  assert.equal(matchShortcut(press('Ctrl+Alt+T'), atPrompt), null);
  assert.equal(matchShortcut(press('a'), atPrompt), null);
});

test('the palette can be opened from anywhere', () => {
  assert.equal(matchShortcut(press('Ctrl+K'), elsewhere), 'palette');
  assert.equal(matchShortcut(press('Ctrl+Shift+K'), inVim), 'palette');
});

test('Ctrl+Shift+Tab works in WebKitGTK, which has no name for Shift+Tab', () => {
  const event = { ...press('Ctrl+Shift+Tab'), key: 'Unidentified', code: 'Tab' };
  assert.equal(matchShortcut(event, atPrompt), 'previous-tab');
  assert.equal(matchShortcut({ ...event, ctrlKey: false }, atPrompt), null, 'Shift+Tab belongs to the shell');
});

test('Ctrl+Shift+arrows move between panes only when there are several', () => {
  const actions = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].map((key) => matchShortcut(press(`Ctrl+Shift+${key}`), inSplit));
  assert.deepEqual(actions, ['pane-left', 'pane-right', 'pane-up', 'pane-down']);
  assert.equal(matchShortcut(press('Ctrl+Shift+ArrowLeft'), atPrompt), null, 'editors select words with it');
  assert.equal(matchShortcut(press('Ctrl+ArrowLeft'), inSplit), null, 'shells jump over words with it');
});
