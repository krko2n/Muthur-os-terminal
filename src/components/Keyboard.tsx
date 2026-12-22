import { useCallback, useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { playSound } from '../audio';
import { characterOf, isCharacterKey, keySequence, modifierOf, type KeyDef, type Modifiers } from '../core/keyboard';
import { useShortcuts } from '../hooks/useShortcuts';
import type { KeyboardPresetId } from '../theme';

interface KeyboardProps {
  layout: string;
  preset: KeyboardPresetId;
  onLayoutChange: (layout: string) => void;
}

type InstalledModules = Partial<Record<'ai' | 'wiki' | 'maps', boolean>>;

const AVAILABLE_LAYOUTS = [
  'en-US', 'en-GB', 'en-DVORAK', 'en-COLEMAK',
  'de-DE', 'fr-FR', 'es-ES', 'it-IT', 'pt-BR',
  'sv-SE', 'da-DK', 'nl-BE', 'hu-HU', 'tr-TR-Q',
];

const NO_MODIFIERS: Modifiers = { shift: false, caps: false, ctrl: false, alt: false, altgr: false };

const ARROW_TURNS: Record<string, number> = { ArrowUp: 0, ArrowRight: 90, ArrowDown: 180, ArrowLeft: 270 };

/** The same key on the panel for keys that exist twice on a real keyboard. */
function panelCode(code: string) {
  if (code === 'NumpadEnter') return 'Enter';
  return code;
}

export default function Keyboard({ layout, preset, onLayoutChange }: KeyboardProps) {
  const [rows, setRows] = useState<KeyDef[][]>([]);
  const [pressed, setPressed] = useState<ReadonlySet<string>>(new Set());
  const [blinking, setBlinking] = useState<ReadonlySet<string>>(new Set());
  // Held on the real keyboard, and tapped on the panel. A tapped modifier
  // applies to the next key, like on a phone.
  const [held, setHeld] = useState<Modifiers>(NO_MODIFIERS);
  const [tapped, setTapped] = useState<Modifiers>(NO_MODIFIERS);
  const [privacy, setPrivacy] = useState(false);
  const [installed, setInstalled] = useState<InstalledModules | null>(null);

  useEffect(() => {
    let current = true;
    fetch(`/keyboards/${layout}.json`)
      .then((response) => response.json())
      .then((data) => current && setRows(data.rows))
      .catch((error) => console.error(`Keyboard layout ${layout} could not be loaded:`, error));
    return () => { current = false; };
  }, [layout]);

  useEffect(() => {
    const refresh = () => invoke<{ modules?: InstalledModules }>('get_offline_pack_status', { summary: true })
      .then((status) => setInstalled(status.modules ?? null))
      .catch(() => setInstalled(null));
    void refresh();
    const timer = window.setInterval(refresh, 60_000);
    return () => window.clearInterval(timer);
  }, []);

  const hasAltGr = useMemo(() => rows.some((row) => row.some((key) => key.altgr)), [rows]);

  const release = useCallback((code: string) => {
    setPressed((prev) => {
      const next = new Set(prev);
      next.delete(code);
      return next;
    });
    // eDEX-UI blinks a key once after it is released.
    setBlinking((prev) => new Set(prev).add(code));
    window.setTimeout(() => setBlinking((prev) => {
      const next = new Set(prev);
      next.delete(code);
      return next;
    }), 500);
  }, []);

  useShortcuts({ privacy: () => setPrivacy((prev) => !prev) });

  // Capture phase: the terminal stops the keys it handles, and those are
  // exactly the ones worth showing here.
  useEffect(() => {
    const readModifiers = (event: KeyboardEvent) => setHeld({
      shift: event.shiftKey,
      caps: event.getModifierState('CapsLock'),
      ctrl: event.ctrlKey,
      alt: event.altKey,
      altgr: event.getModifierState('AltGraph'),
    });
    const down = (event: KeyboardEvent) => {
      readModifiers(event);
      // Never light up keys while the panel is veiled: that is its purpose.
      if (privacy || event.repeat) return;
      const code = panelCode(event.code);
      setPressed((prev) => new Set(prev).add(code));
      playSound(code === 'Enter' ? 'granted' : 'keyboard', code === 'Enter' ? 0.1 : 0.08);
    };
    const up = (event: KeyboardEvent) => {
      readModifiers(event);
      if (!privacy) release(panelCode(event.code));
    };
    // The key-up goes to another window after Alt+Tab; do not leave it lit.
    const clear = () => {
      setPressed(new Set());
      setHeld((prev) => ({ ...NO_MODIFIERS, caps: prev.caps }));
    };
    window.addEventListener('keydown', down, true);
    window.addEventListener('keyup', up, true);
    window.addEventListener('blur', clear);
    return () => {
      window.removeEventListener('keydown', down, true);
      window.removeEventListener('keyup', up, true);
      window.removeEventListener('blur', clear);
    };
  }, [privacy, release]);

  const mods: Modifiers = {
    shift: held.shift || tapped.shift,
    caps: held.caps !== tapped.caps,
    ctrl: held.ctrl || tapped.ctrl,
    alt: held.alt || tapped.alt,
    altgr: held.altgr || tapped.altgr,
  };

  const modifierFor = (code: string) => {
    const modifier = modifierOf(code);
    return modifier === 'altgr' && !hasAltGr ? 'alt' : modifier;
  };

  const tap = (key: KeyDef) => {
    const modifier = modifierFor(key.code);
    if (modifier) {
      setTapped((prev) => ({ ...prev, [modifier]: !prev[modifier] }));
      playSound('keyboard', 0.08);
      return;
    }
    const data = keySequence(key, mods, preset);
    if (!data) return;
    window.dispatchEvent(new CustomEvent('virtual-key', { detail: data }));
    setTapped((prev) => ({ ...NO_MODIFIERS, caps: prev.caps }));

    const code = key.code === 'Enter2' ? 'Enter' : key.code;
    playSound(code === 'Enter' ? 'granted' : 'keyboard', 0.1);
    setPressed((prev) => new Set(prev).add(code));
    window.setTimeout(() => release(code), 150);
  };

  const legend = (key: KeyDef) => {
    if (key.code === 'Space' || key.code === 'Enter2') return '';
    if (!isCharacterKey(key)) return key.lower;
    return characterOf(key, mods);
  };

  return (
    <div className={`edex-keyboard-shell ${privacy ? 'opacity-35' : ''}`}>
      <div className="edex-keyboard-header">
        <div className="flex items-center gap-[0.7vh] min-w-0">
          <span className="edex-keyboard-title">INPUT MATRIX</span>
          <span className="edex-status-chip">{preset}</span>
          {(['ai', 'wiki', 'maps'] as const).filter((id) => installed?.[id]).map((id) => (
            <span key={id} className="edex-status-chip">OFFLINE {id}</span>
          ))}
        </div>
        <select aria-label="Keyboard layout" value={layout} onChange={(event) => onLayoutChange(event.target.value)} className="edex-layout-select">
          {AVAILABLE_LAYOUTS.map((name) => <option key={name} value={name}>{name}</option>)}
        </select>
      </div>

      <div className="edex-keyboard-grid">
        {rows.map((row, rowIndex) => (
          <div key={rowIndex} className="edex-keyboard-row keyboard-row-intro" style={{ animationDelay: `${Math.abs(rowIndex - 2) * 0.1}s` }}>
            {row.map((key) => {
              const code = key.code === 'Enter2' ? 'Enter' : key.code;
              const modifier = modifierFor(key.code);
              const active = pressed.has(code) || Boolean(modifier && (tapped[modifier] || (modifier === 'caps' && mods.caps)));
              const character = isCharacterKey(key);
              // Letters need no second legend: it is the same letter.
              const showShift = character && key.lower.toLocaleUpperCase() !== key.shift.toLocaleUpperCase();
              return (
                <div
                  key={key.code}
                  onPointerDown={(event) => {
                    event.preventDefault();
                    tap(key);
                  }}
                  className={[
                    'edex-key',
                    !character && 'edex-key-mod',
                    key.code === 'Space' && 'edex-key-space',
                    key.code === 'Enter' && 'edex-key-enter enter-key-top',
                    key.code === 'Enter2' && 'edex-key-enter-bottom',
                    active && 'edex-key-active',
                    !active && blinking.has(code) && 'edex-key-blink',
                  ].filter(Boolean).join(' ')}
                  style={{ flex: key.w }}
                >
                  {key.code in ARROW_TURNS ? (
                    <svg viewBox="0 0 10 10" aria-label={key.lower} className="edex-key-arrow" style={{ transform: `rotate(${ARROW_TURNS[key.code]}deg)` }}>
                      <path d="M2 6.5 L5 3.5 L8 6.5" />
                    </svg>
                  ) : (
                    <span className="edex-key-label">{legend(key)}</span>
                  )}
                  {showShift && <span className="edex-key-shift">{mods.shift ? key.lower : key.shift}</span>}
                  {key.altgr && <span className="edex-key-altgr">{key.altgr}</span>}
                </div>
              );
            })}
          </div>
        ))}
      </div>

      <div className="edex-keyboard-footer">
        <span className={mods.caps ? 'text-muthur-primary' : ''}>CAPS {mods.caps ? 'ON' : 'OFF'}</span>
        <span>{(['ctrl', 'alt', 'altgr', 'shift'] as const).filter((name) => mods[name]).join(' + ').toUpperCase() || 'NO MODIFIER'}</span>
        <span>{privacy ? 'TYPING HIDDEN' : 'TYPING SHOWN'}</span>
      </div>
    </div>
  );
}
