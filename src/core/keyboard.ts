// What the on-screen keyboard sends to the shell.
// No React, no Tauri: covered by unit tests.

export interface KeyDef {
  /** KeyboardEvent.code of the key in the same place on a real keyboard. */
  code: string;
  lower: string;
  shift: string;
  altgr?: string;
  w: number;
}

export interface Modifiers {
  shift: boolean;
  caps: boolean;
  ctrl: boolean;
  alt: boolean;
  altgr: boolean;
}

const MODIFIER_CODES: Record<string, keyof Modifiers> = {
  ShiftLeft: 'shift',
  ShiftRight: 'shift',
  CapsLock: 'caps',
  ControlLeft: 'ctrl',
  ControlRight: 'ctrl',
  AltLeft: 'alt',
  AltRight: 'altgr',
};

const FIXED: Record<string, string> = {
  Space: ' ',
  Enter: '\r',
  Enter2: '\r',
  Tab: '\t',
  Backspace: '\x7f',
  Escape: '\x1b',
};

const ARROWS: Record<string, string> = { ArrowUp: 'A', ArrowDown: 'B', ArrowRight: 'C', ArrowLeft: 'D' };
const WASD: Record<string, string> = { KeyW: 'ArrowUp', KeyA: 'ArrowLeft', KeyS: 'ArrowDown', KeyD: 'ArrowRight' };

export function modifierOf(code: string): keyof Modifiers | null {
  return MODIFIER_CODES[code] ?? null;
}

/** True for keys that print a character, as opposed to Tab, Shift or arrows. */
export function isCharacterKey(key: KeyDef): boolean {
  return !(key.code in FIXED) && !(key.code in ARROWS) && !modifierOf(key.code) && !key.code.startsWith('Meta');
}

function isLetter(key: KeyDef): boolean {
  return key.lower !== key.shift && key.lower.toLocaleUpperCase() === key.shift.toLocaleUpperCase();
}

/** The character the key stands for with these modifiers. */
export function characterOf(key: KeyDef, mods: Pick<Modifiers, 'shift' | 'caps' | 'altgr'>): string {
  if (mods.altgr && key.altgr) return key.altgr;
  const upper = isLetter(key) ? mods.shift !== mods.caps : mods.shift;
  return upper ? key.shift : key.lower;
}

/** Bytes for the terminal, or '' for keys that send nothing on their own. */
export function keySequence(key: KeyDef, mods: Modifiers, preset = 'terminal'): string {
  const code = preset === 'gaming' ? WASD[key.code] ?? key.code : key.code;

  if (code in ARROWS) {
    const state = 1 + (mods.shift ? 1 : 0) + (mods.alt ? 2 : 0) + (mods.ctrl ? 4 : 0);
    return state === 1 ? `\x1b[${ARROWS[code]}` : `\x1b[1;${state}${ARROWS[code]}`;
  }
  if (code === 'Tab' && mods.shift) return '\x1b[Z';

  let text = FIXED[code] ?? (isCharacterKey(key) ? characterOf(key, mods) : '');
  if (!text) return '';
  if (mods.ctrl) {
    if (text === ' ') text = '\0';
    // Ctrl+A is 1 ... Ctrl+Z is 26, Ctrl+[ is Escape and so on.
    else if (/^[a-z@[\\\]^_]$/i.test(text)) text = String.fromCharCode(text.toUpperCase().charCodeAt(0) & 0x1f);
  }
  return mods.alt ? `\x1b${text}` : text;
}
