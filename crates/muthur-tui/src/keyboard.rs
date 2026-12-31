//! The keyboard layouts of the desktop edition, and the keyboard on the
//! screen: what its keys say, what a click on one types, and which key lights
//! up when the same key is pressed on the real keyboard.
//!
//! A layout names every key by its place (`KeyQ` is the key right of Tab,
//! whatever it types), so the same tables also tell a renderer that reads the
//! keyboard itself which character a key stands for.

use crate::graphics::{Kind, Picture};
use crate::theme::{Palette, Role};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

/// How long a key stays lit after it was pressed.
const LIT_FOR: Duration = Duration::from_millis(180);

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct KeyDef {
    /// The key in the same place on a real keyboard, as browsers name it.
    pub code: String,
    pub lower: String,
    pub shift: String,
    #[serde(default)]
    pub altgr: Option<String>,
    /// Its width in keys.
    pub w: f32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Layout {
    pub rows: Vec<Vec<KeyDef>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub caps: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub altgr: bool,
}

macro_rules! layouts {
    ($($id:literal),*) => {
        [$(($id, include_str!(concat!("../../../public/keyboards/", $id, ".json")))),*]
    };
}

const FILES: [(&str, &str); 14] = layouts!(
    "en-US",
    "en-GB",
    "en-DVORAK",
    "en-COLEMAK",
    "de-DE",
    "fr-FR",
    "es-ES",
    "it-IT",
    "pt-BR",
    "sv-SE",
    "da-DK",
    "nl-BE",
    "hu-HU",
    "tr-TR-Q"
);

/// The layout with this name; the first one for a name that is not known.
pub fn layout(id: &str) -> &'static Layout {
    static LAYOUTS: OnceLock<Vec<(&'static str, Layout)>> = OnceLock::new();
    let layouts = LAYOUTS.get_or_init(|| {
        FILES
            .iter()
            .filter_map(|(id, file)| Some((*id, serde_json::from_str(file).ok()?)))
            .collect()
    });
    layouts
        .iter()
        .find(|(known, _)| *known == id)
        .or(layouts.first())
        .map(|(_, layout)| layout)
        .expect("the layouts are part of the program")
}

impl Layout {
    pub fn key(&self, code: &str) -> Option<&KeyDef> {
        self.rows.iter().flatten().find(|key| key.code == code)
    }
}

/// Which modifier a key is.
pub fn modifier_of(code: &str) -> Option<fn(&mut Modifiers) -> &mut bool> {
    Some(match code {
        "ShiftLeft" | "ShiftRight" => |modifiers| &mut modifiers.shift,
        "CapsLock" => |modifiers| &mut modifiers.caps,
        "ControlLeft" | "ControlRight" => |modifiers| &mut modifiers.ctrl,
        "AltLeft" => |modifiers| &mut modifiers.alt,
        "AltRight" => |modifiers| &mut modifiers.altgr,
        _ => return None,
    })
}

/// The key a place stands for when it types no character.
fn fixed(code: &str) -> Option<KeyCode> {
    Some(match code {
        "Space" => KeyCode::Char(' '),
        "Enter" | "Enter2" => KeyCode::Enter,
        "Tab" => KeyCode::Tab,
        "Backspace" => KeyCode::Backspace,
        "Escape" => KeyCode::Esc,
        "ArrowUp" => KeyCode::Up,
        "ArrowDown" => KeyCode::Down,
        "ArrowLeft" => KeyCode::Left,
        "ArrowRight" => KeyCode::Right,
        _ => return None,
    })
}

/// True for keys that print a character, as opposed to Tab, Shift or arrows.
pub fn is_character_key(key: &KeyDef) -> bool {
    fixed(&key.code).is_none() && modifier_of(&key.code).is_none() && !key.code.starts_with("Meta")
}

fn is_letter(key: &KeyDef) -> bool {
    key.lower != key.shift && key.lower.to_uppercase() == key.shift.to_uppercase()
}

/// The character the key stands for with these modifiers.
pub fn character_of(key: &KeyDef, modifiers: Modifiers) -> &str {
    if let Some(third) = key.altgr.as_deref().filter(|_| modifiers.altgr) {
        return third;
    }
    let upper = if is_letter(key) {
        modifiers.shift != modifiers.caps
    } else {
        modifiers.shift
    };
    if upper {
        &key.shift
    } else {
        &key.lower
    }
}

/// What a key types with these modifiers: `None` for keys that type nothing
/// on their own. `gaming` has W, A, S and D send the arrow keys.
pub fn key_event(key: &KeyDef, modifiers: Modifiers, gaming: bool) -> Option<KeyEvent> {
    let code = match (gaming, key.code.as_str()) {
        (true, "KeyW") => "ArrowUp",
        (true, "KeyA") => "ArrowLeft",
        (true, "KeyS") => "ArrowDown",
        (true, "KeyD") => "ArrowRight",
        (_, code) => code,
    };
    let mut held = KeyModifiers::NONE;
    held.set(KeyModifiers::CONTROL, modifiers.ctrl);
    held.set(KeyModifiers::ALT, modifiers.alt);
    if let Some(named) = fixed(code) {
        if named == KeyCode::Tab && modifiers.shift {
            return Some(KeyEvent::new(KeyCode::BackTab, held | KeyModifiers::SHIFT));
        }
        held.set(KeyModifiers::SHIFT, modifiers.shift);
        return Some(KeyEvent::new(named, held));
    }
    if !is_character_key(key) {
        return None;
    }
    let character = character_of(key, modifiers).chars().next()?;
    held.set(KeyModifiers::SHIFT, modifiers.shift);
    Some(KeyEvent::new(KeyCode::Char(character), held))
}

/// The place of the key that types `event` on this layout.
pub fn place_of<'a>(layout: &'a Layout, event: &KeyEvent) -> Option<&'a str> {
    let keys = || layout.rows.iter().flatten();
    let named = |code: KeyCode| {
        keys()
            .find(|key| fixed(&key.code) == Some(code))
            .map(|key| key.code.as_str())
    };
    match event.code {
        KeyCode::Char(' ') => Some("Space"),
        KeyCode::Char(character) => {
            let mut text = [0; 4];
            let text: &str = character.encode_utf8(&mut text);
            let lower = character.to_lowercase().to_string();
            keys()
                .filter(|key| is_character_key(key))
                .find(|key| {
                    key.lower == text
                        || key.shift == text
                        || key.altgr.as_deref() == Some(text)
                        || key.lower == lower
                })
                .map(|key| key.code.as_str())
        }
        KeyCode::BackTab => Some("Tab"),
        code => named(code),
    }
}

/// What a click on the panel leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// A key that types.
    Typed(KeyEvent),
    /// A modifier was switched.
    Held,
    Nothing,
}

/// The keyboard on the screen.
#[derive(Debug, Default)]
pub struct KeyboardPanel {
    pub modifiers: Modifiers,
    /// The key that was pressed last, and when.
    lit: Option<(String, Instant)>,
}

impl KeyboardPanel {
    /// A click on the key in row `row` at place `at`. Shift, Ctrl and Alt
    /// hold for the next key; Caps Lock stays until it is clicked again.
    pub fn click(&mut self, layout: &Layout, row: usize, at: usize, gaming: bool) -> Pressed {
        let Some(key) = layout.rows.get(row).and_then(|row| row.get(at)) else {
            return Pressed::Nothing;
        };
        if let Some(modifier) = modifier_of(&key.code) {
            let held = modifier(&mut self.modifiers);
            *held = !*held;
            return Pressed::Held;
        }
        let Some(event) = key_event(key, self.modifiers, gaming) else {
            return Pressed::Nothing;
        };
        self.lit = Some((key.code.clone(), Instant::now()));
        self.modifiers = Modifiers {
            caps: self.modifiers.caps,
            ..Modifiers::default()
        };
        Pressed::Typed(event)
    }

    /// A key of the real keyboard was pressed: the same key lights up.
    pub fn pressed(&mut self, layout: &Layout, event: &KeyEvent) {
        self.lit = place_of(layout, event).map(|code| (code.to_string(), Instant::now()));
    }

    /// When the lit key goes dark again, while one is lit.
    pub fn lit_until(&self, now: Instant) -> Option<Instant> {
        let (_, at) = self.lit.as_ref()?;
        Some(*at + LIT_FOR).filter(|until| *until > now)
    }

    /// The label on a key.
    fn label(key: &KeyDef, modifiers: Modifiers) -> String {
        match key.code.as_str() {
            "ArrowUp" => "\u{2191}".into(),
            "ArrowDown" => "\u{2193}".into(),
            "ArrowLeft" => "\u{2190}".into(),
            "ArrowRight" => "\u{2192}".into(),
            _ if is_character_key(key) => character_of(key, modifiers).to_string(),
            _ => key.lower.to_uppercase(),
        }
    }

    /// Where the keys are in `area`: for each row, each key's cells.
    pub fn places(layout: &Layout, area: Rect) -> Vec<Vec<Rect>> {
        let rows = layout.rows.len().max(1) as u16;
        let tall = (area.height / rows).min(3);
        if tall == 0 || area.width < 30 {
            return Vec::new();
        }
        let widest = layout
            .rows
            .iter()
            .map(|row| row.iter().map(|key| key.w).sum::<f32>())
            .fold(1.0, f32::max);
        // Whole cells for a key of width 1, so that the rows line up.
        let unit = (f32::from(area.width) / widest).floor().clamp(2.0, 9.0);
        let wide = (widest * unit).round() as u16;
        let left = area.x + (area.width - wide.min(area.width)) / 2;
        let top = area.y + (area.height - tall * rows) / 2;
        layout
            .rows
            .iter()
            .enumerate()
            .map(|(number, row)| {
                let mut used = 0.0;
                row.iter()
                    .map(|key| {
                        let from = (used * unit).round() as u16;
                        used += key.w;
                        let to = ((used * unit).round() as u16).min(area.width);
                        Rect::new(
                            left + from,
                            top + number as u16 * tall,
                            to.saturating_sub(from),
                            tall,
                        )
                    })
                    .collect()
            })
            .collect()
    }

    /// Draws the keys. `hide` leaves out which key was pressed: for typing a
    /// password while someone watches.
    pub fn draw(
        &self,
        buffer: &mut Buffer,
        area: Rect,
        layout: &Layout,
        hide: bool,
        palette: &Palette,
        pictures: &mut Vec<Picture>,
    ) -> Vec<Vec<Rect>> {
        let places = Self::places(layout, area);
        let now = Instant::now();
        let lit = self
            .lit
            .as_ref()
            .filter(|(_, at)| !hide && now.duration_since(*at) < LIT_FOR)
            .map(|(code, _)| code.as_str());
        for (row, keys) in layout.rows.iter().zip(&places) {
            for (key, place) in row.iter().zip(keys) {
                if place.is_empty() {
                    continue;
                }
                let held = modifier_of(&key.code).is_some_and(|modifier| {
                    let mut modifiers = self.modifiers;
                    *modifier(&mut modifiers)
                });
                let on = held || lit == Some(key.code.as_str());
                let role = match (on, is_character_key(key)) {
                    (true, _) => Role::Accent,
                    (false, true) => Role::Text,
                    (false, false) => Role::Label,
                };
                pictures.push(Picture {
                    area: *place,
                    kind: Kind::Frame {
                        color: palette.color(if on { Role::Accent } else { Role::AccentDim }),
                        fill: if on { 0.25 } else { 0.0 },
                    },
                });
                let label = Self::label(key, self.modifiers);
                let room = usize::from(place.width.saturating_sub(2));
                let label = crate::panels::fit(&label, room, "");
                if place.height % 2 == 0 {
                    // The middle of the key is between two rows: the
                    // renderer writes on it.
                    pictures.push(Picture {
                        area: *place,
                        kind: Kind::Label {
                            text: label,
                            color: palette.color(role),
                        },
                    });
                    continue;
                }
                let x = place.x + (place.width - label.width() as u16) / 2;
                let y = place.y + place.height / 2;
                buffer.set_string(x, y, &label, palette.style(role));
            }
        }
        places
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::KEYBOARD_LAYOUTS;

    fn key<'a>(layout: &'a Layout, code: &str) -> &'a KeyDef {
        layout.key(code).expect("the key is on the layout")
    }

    const NONE: Modifiers = Modifiers {
        shift: false,
        caps: false,
        ctrl: false,
        alt: false,
        altgr: false,
    };

    #[test]
    fn every_layout_of_the_settings_is_there_and_has_five_rows() {
        for id in KEYBOARD_LAYOUTS {
            let layout = layout(id);
            assert_eq!(layout.rows.len(), 5, "{id}");
            assert!(layout.key("KeyQ").is_some() && layout.key("Space").is_some());
        }
        // They are not all the same one.
        assert_eq!(key(layout("de-DE"), "KeyY").lower, "z");
        assert_eq!(key(layout("fr-FR"), "KeyQ").lower, "a");
        assert_eq!(layout("no such layout"), layout("en-US"));
    }

    #[test]
    fn shift_caps_and_the_third_level_pick_the_character() {
        let german = layout("de-DE");
        let shift = Modifiers {
            shift: true,
            ..NONE
        };
        let caps = Modifiers { caps: true, ..NONE };
        let both = Modifiers {
            shift: true,
            caps: true,
            ..NONE
        };
        let third = Modifiers {
            altgr: true,
            ..NONE
        };
        let letter = key(german, "KeyA");
        assert_eq!(character_of(letter, NONE), "a");
        assert_eq!(character_of(letter, shift), "A");
        assert_eq!(character_of(letter, caps), "A");
        assert_eq!(character_of(letter, both), "a", "Shift undoes Caps Lock");
        // Caps Lock leaves digits alone.
        let seven = key(german, "Digit7");
        assert_eq!(character_of(seven, caps), "7");
        assert_eq!(character_of(seven, shift), "/");
        assert_eq!(character_of(seven, third), "{");
        // A key without a third level keeps its first.
        assert_eq!(character_of(letter, third), "a");
    }

    #[test]
    fn keys_type_what_a_real_keyboard_would() {
        let us = layout("en-US");
        let event = |code: &str, modifiers| key_event(key(us, code), modifiers, false);
        let ctrl = Modifiers { ctrl: true, ..NONE };
        let shift = Modifiers {
            shift: true,
            ..NONE
        };
        assert_eq!(
            event("KeyC", ctrl),
            Some(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL))
        );
        assert_eq!(
            event("Digit1", shift),
            Some(KeyEvent::new(KeyCode::Char('!'), KeyModifiers::SHIFT))
        );
        assert_eq!(
            event("Tab", shift),
            Some(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT))
        );
        assert_eq!(
            event("ArrowLeft", NONE),
            Some(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE))
        );
        assert_eq!(event("ShiftLeft", NONE), None);
        assert_eq!(event("MetaLeft", NONE), None);
        // The gaming preset turns W A S D into arrows, and nothing else.
        let gaming = |code: &str| key_event(key(us, code), NONE, true).map(|event| event.code);
        assert_eq!(gaming("KeyW"), Some(KeyCode::Up));
        assert_eq!(gaming("KeyD"), Some(KeyCode::Right));
        assert_eq!(gaming("KeyE"), Some(KeyCode::Char('e')));
    }

    #[test]
    fn a_click_types_and_modifiers_hold_for_one_key() {
        let us = layout("en-US");
        let find = |code: &str| {
            us.rows
                .iter()
                .enumerate()
                .find_map(|(row, keys)| {
                    let at = keys.iter().position(|key| key.code == code)?;
                    Some((row, at))
                })
                .expect("the key is on the layout")
        };
        let mut panel = KeyboardPanel::default();
        let mut click = |code: &str| {
            let (row, at) = find(code);
            panel.click(us, row, at, false)
        };
        assert_eq!(click("ShiftLeft"), Pressed::Held);
        assert_eq!(
            click("KeyA"),
            Pressed::Typed(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT))
        );
        // Shift is used up; Caps Lock stays.
        assert_eq!(
            click("KeyA"),
            Pressed::Typed(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE))
        );
        assert_eq!(click("CapsLock"), Pressed::Held);
        for _ in 0..2 {
            assert_eq!(
                click("KeyB"),
                Pressed::Typed(KeyEvent::new(KeyCode::Char('B'), KeyModifiers::NONE))
            );
        }
        assert_eq!(click("MetaLeft"), Pressed::Nothing);
        assert_eq!(panel.click(us, 9, 0, false), Pressed::Nothing);
    }

    #[test]
    fn a_real_key_lights_the_key_in_its_place() {
        let german = layout("de-DE");
        let place = |code, modifiers| place_of(german, &KeyEvent::new(code, modifiers));
        assert_eq!(place(KeyCode::Char('z'), KeyModifiers::NONE), Some("KeyY"));
        assert_eq!(place(KeyCode::Char('Z'), KeyModifiers::SHIFT), Some("KeyY"));
        assert_eq!(
            place(KeyCode::Char('{'), KeyModifiers::NONE),
            Some("Digit7")
        );
        assert_eq!(place(KeyCode::Char(' '), KeyModifiers::NONE), Some("Space"));
        assert_eq!(place(KeyCode::Enter, KeyModifiers::NONE), Some("Enter"));
        assert_eq!(place(KeyCode::F(5), KeyModifiers::NONE), None);
    }

    #[test]
    fn keys_fill_their_rows_without_overlapping() {
        let us = layout("en-US");
        let area = Rect::new(10, 20, 100, 16);
        let places = KeyboardPanel::places(us, area);
        assert_eq!(places.len(), 5);
        for row in &places {
            for pair in row.windows(2) {
                assert_eq!(pair[0].right(), pair[1].x, "keys touch and do not overlap");
            }
            let (first, last) = (row[0], row[row.len() - 1]);
            assert!(first.x >= area.x && last.right() <= area.right());
            assert!(first.y >= area.y && first.bottom() <= area.bottom());
        }
        // The space bar is the widest key.
        let space = places[4][3];
        assert!(places.iter().flatten().all(|key| key.width <= space.width));
        // No room, no keys.
        assert!(KeyboardPanel::places(us, Rect::new(0, 0, 20, 3)).is_empty());
    }
}
