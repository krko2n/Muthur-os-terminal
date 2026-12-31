//! What a key press means, and how keys are passed on to a shell.
//!
//! A text console cannot tell Ctrl+Shift+T from Ctrl+T, so the shortcuts of
//! the desktop edition do not exist here. Instead one key, Ctrl+Space, opens
//! the commands, and the next key picks one. The letters are the same as on
//! the desktop: T new tab, W close, D split right, S split down.

use crate::layout::Side;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    ClosePane,
}

/// What the power menu can do to the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    Off,
    Restart,
}

/// A step in the theme picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeStep {
    Previous,
    Next,
    /// Keep the theme that is shown.
    Keep,
    /// Back to the theme from before the picker.
    Revert,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Keys go to the shell.
    #[default]
    Normal,
    /// Ctrl+Space was pressed: the next key is a command.
    Command,
    /// The arrows move the borders of the pane.
    Resize,
    /// The arrows and Page Up/Down look back through the output.
    Scroll,
    /// Waiting for y or n.
    Confirm(Confirm),
    /// The power menu: leave, power off or restart.
    Power,
    /// The machine is about to be powered off or restarted; any key stops it.
    Countdown(PowerAction),
    /// The arrows try the themes.
    Themes,
    /// The command palette is open: typing finds a command.
    Palette,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollBy {
    Lines(i32),
    PageUp,
    PageDown,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Nothing to do, apart from showing the new mode.
    None,
    /// The key belongs to the program in the pane.
    Forward(KeyEvent),
    NewTab,
    /// Close the pane, and the tab with its last pane.
    ClosePane,
    NextTab,
    PreviousTab,
    /// Counted from 0.
    GoToTab(usize),
    SplitRight,
    SplitDown,
    Focus(Side),
    Resize(Side),
    Scroll(ScrollBy),
    TogglePanels,
    /// Type into the assistant panel.
    Ask,
    /// Use the file manager.
    Files,
    /// Open a web tab.
    Web,
    /// The theme picker was opened.
    OpenThemes,
    Theme(ThemeStep),
    /// Leave MUTHUR; the shells are closed.
    Leave,
    /// Count down to a power action.
    Countdown(PowerAction),
    CancelCountdown,
    /// The answer to a question was yes.
    Confirmed(Confirm),
    /// Open the command palette.
    Palette,
    /// A key for the command palette.
    PaletteKey(KeyEvent),
    /// Copy what is selected in the shell.
    Copy,
    /// Paste what was copied last.
    Paste,
    /// The file manager as a list, or as tiles.
    FileView,
    /// Show, or stop showing, which keys are pressed on the keyboard panel.
    Privacy,
}

/// One line of the key help: the key and what it does.
pub const COMMANDS: [(&str, &str); 17] = [
    ("T", "new tab"),
    ("W", "close"),
    ("N P", "next, previous tab"),
    ("1-9", "go to tab"),
    ("D", "split right"),
    ("S", "split down"),
    ("Arrows", "other pane"),
    ("R", "resize"),
    ("PgUp", "scroll back"),
    ("A", "ask AI"),
    ("F", "files"),
    ("G", "web tab"),
    ("B", "panels"),
    ("M", "theme"),
    ("K", "all commands"),
    ("Q", "power"),
    ("Esc", "cancel"),
];

/// Ctrl+Space. A console sends it as the NUL character, as Ctrl+@ and Ctrl+2.
pub fn is_command_key(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char(' ' | '@' | '2'))
}

fn arrow(code: KeyCode) -> Option<Side> {
    match code {
        KeyCode::Left => Some(Side::Left),
        KeyCode::Right => Some(Side::Right),
        KeyCode::Up => Some(Side::Up),
        KeyCode::Down => Some(Side::Down),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct Keys {
    pub mode: Mode,
    /// The keyboard tells Ctrl+Shift+T from Ctrl+T: the shortcuts of the
    /// desktop edition work as well as Ctrl+Space.
    pub shortcuts: bool,
    /// The focused shell shows a full-screen program, which gets F1.
    pub full_screen: bool,
    /// The focused shell shares its tab with others.
    pub split: bool,
    /// Typing goes to a shell.
    pub in_shell: bool,
}

/// The shortcut of the desktop edition a key is, if it is one. Keys that
/// shells and full-screen programs use themselves are left to them.
fn shortcut(key: &KeyEvent, keys: &Keys) -> Option<Action> {
    let has = |modifier| key.modifiers.contains(modifier);
    if has(KeyModifiers::ALT) || has(KeyModifiers::SUPER) {
        return None;
    }
    let (control, shift) = (has(KeyModifiers::CONTROL), has(KeyModifiers::SHIFT));
    match key.code {
        KeyCode::Tab if control && shift => Some(Action::PreviousTab),
        KeyCode::BackTab if control => Some(Action::PreviousTab),
        KeyCode::Tab if control => Some(Action::NextTab),
        // Editors use these to select words, so they are only taken in a
        // split.
        code if control && shift && arrow(code).is_some() => {
            arrow(code).filter(|_| keys.split).map(Action::Focus)
        }
        KeyCode::Char(letter) if control && shift => match letter.to_ascii_lowercase() {
            't' => Some(Action::NewTab),
            'w' => Some(Action::ClosePane),
            'd' => Some(Action::SplitRight),
            's' => Some(Action::SplitDown),
            'c' => Some(Action::Copy),
            'v' => Some(Action::Paste),
            'l' => Some(Action::FileView),
            'p' => Some(Action::Privacy),
            'k' => Some(Action::Palette),
            _ => None,
        },
        KeyCode::F(1) if !control && !shift => (!keys.full_screen).then_some(Action::Palette),
        KeyCode::Char('k' | 'K') if control => (!keys.in_shell).then_some(Action::Palette),
        _ => None,
    }
}

impl Keys {
    /// Takes one key press and says what to do. Changes the mode itself; the
    /// interface sets [`Mode::Confirm`] when an action needs a yes first.
    pub fn press(&mut self, key: KeyEvent) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::None;
        }
        match self.mode {
            Mode::Normal if is_command_key(&key) => {
                self.mode = Mode::Command;
                Action::None
            }
            Mode::Normal => match shortcut(&key, self).filter(|_| self.shortcuts) {
                Some(Action::Palette) => {
                    self.mode = Mode::Palette;
                    Action::Palette
                }
                Some(action) => action,
                None => Action::Forward(key),
            },
            Mode::Palette => Action::PaletteKey(key),
            Mode::Command => {
                self.mode = Mode::Normal;
                self.command(key)
            }
            Mode::Resize => match arrow(key.code) {
                Some(side) => Action::Resize(side),
                None => {
                    if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                        self.mode = Mode::Normal;
                    }
                    Action::None
                }
            },
            Mode::Scroll => match key.code {
                KeyCode::PageUp => Action::Scroll(ScrollBy::PageUp),
                KeyCode::PageDown => Action::Scroll(ScrollBy::PageDown),
                KeyCode::Up => Action::Scroll(ScrollBy::Lines(1)),
                KeyCode::Down => Action::Scroll(ScrollBy::Lines(-1)),
                KeyCode::Home => Action::Scroll(ScrollBy::Top),
                KeyCode::End => Action::Scroll(ScrollBy::Bottom),
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                    self.mode = Mode::Normal;
                    Action::Scroll(ScrollBy::Bottom)
                }
                _ => Action::None,
            },
            Mode::Confirm(what) => {
                self.mode = Mode::Normal;
                match key.code {
                    KeyCode::Char('y' | 'Y') => Action::Confirmed(what),
                    _ => Action::None,
                }
            }
            Mode::Power => {
                self.mode = Mode::Normal;
                let action = match key.code {
                    KeyCode::Char('l' | 'L') => return Action::Leave,
                    KeyCode::Char('p' | 'P') => PowerAction::Off,
                    KeyCode::Char('r' | 'R') => PowerAction::Restart,
                    _ => return Action::None,
                };
                self.mode = Mode::Countdown(action);
                Action::Countdown(action)
            }
            Mode::Countdown(_) => {
                self.mode = Mode::Normal;
                Action::CancelCountdown
            }
            Mode::Themes => match key.code {
                KeyCode::Left | KeyCode::Up => Action::Theme(ThemeStep::Previous),
                KeyCode::Right | KeyCode::Down => Action::Theme(ThemeStep::Next),
                KeyCode::Enter => {
                    self.mode = Mode::Normal;
                    Action::Theme(ThemeStep::Keep)
                }
                KeyCode::Esc | KeyCode::Char('q') => {
                    self.mode = Mode::Normal;
                    Action::Theme(ThemeStep::Revert)
                }
                _ => Action::None,
            },
        }
    }

    fn command(&mut self, key: KeyEvent) -> Action {
        // Pressed twice, Ctrl+Space is meant for the program in the pane.
        if is_command_key(&key) {
            return Action::Forward(key);
        }
        if let Some(side) = arrow(key.code) {
            return Action::Focus(side);
        }
        match key.code {
            KeyCode::Char(letter) => match letter.to_ascii_lowercase() {
                't' => Action::NewTab,
                'w' => Action::ClosePane,
                'n' => Action::NextTab,
                'p' => Action::PreviousTab,
                'd' => Action::SplitRight,
                's' => Action::SplitDown,
                'b' => Action::TogglePanels,
                'a' => Action::Ask,
                'f' => Action::Files,
                'g' => Action::Web,
                'm' => {
                    self.mode = Mode::Themes;
                    Action::OpenThemes
                }
                'q' => {
                    self.mode = Mode::Power;
                    Action::None
                }
                'r' => {
                    self.mode = Mode::Resize;
                    Action::None
                }
                'k' => {
                    self.mode = Mode::Palette;
                    Action::Palette
                }
                'c' => Action::Copy,
                'v' => Action::Paste,
                '[' => {
                    self.mode = Mode::Scroll;
                    Action::None
                }
                digit @ '1'..='9' => Action::GoToTab(digit as usize - '1' as usize),
                _ => Action::None,
            },
            KeyCode::PageUp => {
                self.mode = Mode::Scroll;
                Action::Scroll(ScrollBy::PageUp)
            }
            _ => Action::None,
        }
    }
}

/// The bytes a key sends to a program, as an xterm would send them: shells
/// are started with TERM=xterm-256color whatever the screen underneath is.
/// `application_cursor` is the mode full-screen programs switch the arrow
/// keys to.
pub fn encode_key(key: &KeyEvent, application_cursor: bool) -> Vec<u8> {
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    // The xterm number for a combination of modifiers.
    let modifier = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(control);

    // Arrows, Home and End: ESC [ A, or ESC O A in application mode.
    let cursor_key = |letter: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{letter}")
        } else if application_cursor {
            format!("\x1bO{letter}")
        } else {
            format!("\x1b[{letter}")
        }
    };
    // Insert, Delete, Page Up/Down, F5 and up: ESC [ number ~.
    let numbered = |number: u8| {
        if modifier > 1 {
            format!("\x1b[{number};{modifier}~")
        } else {
            format!("\x1b[{number}~")
        }
    };
    let with_alt = |bytes: Vec<u8>| {
        if alt {
            [b"\x1b".as_slice(), &bytes].concat()
        } else {
            bytes
        }
    };

    match key.code {
        KeyCode::Char(character) => {
            let mut bytes = Vec::new();
            match control.then(|| control_byte(character)).flatten() {
                Some(byte) => bytes.push(byte),
                None => {
                    let mut buffer = [0; 4];
                    bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                }
            }
            with_alt(bytes)
        }
        KeyCode::Enter => with_alt(vec![b'\r']),
        KeyCode::Tab => with_alt(vec![b'\t']),
        KeyCode::Backspace => with_alt(vec![if control { 0x08 } else { 0x7f }]),
        KeyCode::Esc => with_alt(vec![0x1b]),
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Up => cursor_key('A').into_bytes(),
        KeyCode::Down => cursor_key('B').into_bytes(),
        KeyCode::Right => cursor_key('C').into_bytes(),
        KeyCode::Left => cursor_key('D').into_bytes(),
        KeyCode::Home => cursor_key('H').into_bytes(),
        KeyCode::End => cursor_key('F').into_bytes(),
        KeyCode::Insert => numbered(2).into_bytes(),
        KeyCode::Delete => numbered(3).into_bytes(),
        KeyCode::PageUp => numbered(5).into_bytes(),
        KeyCode::PageDown => numbered(6).into_bytes(),
        KeyCode::F(number @ 1..=4) => {
            let letter = char::from(b'P' + number - 1);
            if modifier > 1 {
                format!("\x1b[1;{modifier}{letter}")
            } else {
                format!("\x1bO{letter}")
            }
            .into_bytes()
        }
        KeyCode::F(number @ 5..=12) => {
            const CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            numbered(CODES[usize::from(number - 5)]).into_bytes()
        }
        _ => Vec::new(),
    }
}

/// The control character of a key, such as 0x03 for Ctrl+C.
fn control_byte(character: char) -> Option<u8> {
    match character.to_ascii_lowercase() {
        letter @ 'a'..='z' => Some(letter as u8 - b'a' + 1),
        ' ' | '@' | '2' => Some(0x00),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '/' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

/// What the mouse did, for a program that asked to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    /// A button went down: 0 left, 1 middle, 2 right.
    Down(u8),
    Up(u8),
    /// The pointer moved with a button held.
    Drag(u8),
    WheelUp,
    WheelDown,
}

/// The bytes that tell a program about the mouse at a cell of its screen,
/// counted from 0. `sgr` is the newer form, which most programs ask for;
/// the old one cannot name cells beyond column 222.
pub fn encode_mouse(mouse: Mouse, column: u16, row: u16, sgr: bool) -> Vec<u8> {
    let (button, released) = match mouse {
        Mouse::Down(button) => (button, false),
        Mouse::Up(button) => (button, true),
        Mouse::Drag(button) => (button + 32, false),
        Mouse::WheelUp => (64, false),
        Mouse::WheelDown => (65, false),
    };
    if sgr {
        let end = if released { 'm' } else { 'M' };
        return format!("\x1b[<{button};{};{}{end}", column + 1, row + 1).into_bytes();
    }
    let place = |cell: u16| u8::try_from(cell + 33).ok();
    let (Some(x), Some(y)) = (place(column), place(row)) else {
        return Vec::new();
    };
    let button = if released { 3 } else { button };
    vec![0x1b, b'[', b'M', button + 32, x, y]
}

/// Pasted text as a program expects it: marked as a paste when it asked for
/// that, so that an editor does not indent it or run it line by line.
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        // The end mark inside the text would end the paste early.
        let text = text.replace("\x1b[201~", "");
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(character: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(character), KeyModifiers::CONTROL)
    }

    fn letter(character: char) -> KeyEvent {
        key(KeyCode::Char(character))
    }

    /// The action of `second` pressed after Ctrl+Space, and the mode after it.
    fn command(second: KeyEvent) -> (Action, Mode) {
        let mut keys = Keys::default();
        assert_eq!(keys.press(ctrl(' ')), Action::None);
        assert_eq!(keys.mode, Mode::Command);
        (keys.press(second), keys.mode)
    }

    #[test]
    fn ordinary_keys_belong_to_the_shell() {
        let mut keys = Keys::default();
        for pressed in [
            letter('t'),
            letter('q'),
            ctrl('c'),
            ctrl('w'),
            key(KeyCode::F(1)),
            key(KeyCode::Esc),
            key(KeyCode::PageUp),
            KeyEvent::new(KeyCode::Left, KeyModifiers::ALT),
        ] {
            assert_eq!(keys.press(pressed), Action::Forward(pressed));
            assert_eq!(keys.mode, Mode::Normal);
        }
    }

    #[test]
    fn ctrl_space_then_a_letter_is_a_command() {
        let normal = Mode::Normal;
        for (pressed, action) in [
            (letter('t'), Action::NewTab),
            (letter('T'), Action::NewTab),
            (letter('w'), Action::ClosePane),
            (letter('n'), Action::NextTab),
            (letter('p'), Action::PreviousTab),
            (letter('1'), Action::GoToTab(0)),
            (letter('9'), Action::GoToTab(8)),
            (letter('d'), Action::SplitRight),
            (letter('s'), Action::SplitDown),
            (letter('b'), Action::TogglePanels),
            (letter('a'), Action::Ask),
            (letter('F'), Action::Files),
            (letter('g'), Action::Web),
            (key(KeyCode::Left), Action::Focus(Side::Left)),
            (key(KeyCode::Down), Action::Focus(Side::Down)),
            (letter('x'), Action::None),
            (letter('0'), Action::None),
            (key(KeyCode::Esc), Action::None),
        ] {
            assert_eq!(command(pressed), (action, normal), "{pressed:?}");
        }
    }

    #[test]
    fn every_command_in_the_help_does_something() {
        for (shown, _) in COMMANDS {
            let pressed = match shown {
                "Arrows" => key(KeyCode::Up),
                "PgUp" => key(KeyCode::PageUp),
                "Esc" => continue,
                text => letter(text.chars().next().unwrap()),
            };
            let (action, mode) = command(pressed);
            assert!(
                action != Action::None || mode != Mode::Normal,
                "{shown} does nothing"
            );
        }
    }

    #[test]
    fn ctrl_space_twice_reaches_the_program() {
        // The console sends the same byte for Ctrl+Space, Ctrl+@ and Ctrl+2.
        for pressed in [ctrl(' '), ctrl('@'), ctrl('2')] {
            assert_eq!(command(pressed), (Action::Forward(pressed), Mode::Normal));
            assert_eq!(encode_key(&pressed, false), [0]);
        }
    }

    #[test]
    fn resizing_keeps_the_arrows_until_it_is_left() {
        let mut keys = Keys::default();
        keys.press(ctrl(' '));
        assert_eq!(keys.press(letter('r')), Action::None);
        assert_eq!(keys.mode, Mode::Resize);
        assert_eq!(keys.press(key(KeyCode::Right)), Action::Resize(Side::Right));
        assert_eq!(keys.press(key(KeyCode::Up)), Action::Resize(Side::Up));
        assert_eq!(keys.press(letter('x')), Action::None);
        assert_eq!(keys.mode, Mode::Resize);
        assert_eq!(keys.press(key(KeyCode::Esc)), Action::None);
        assert_eq!(keys.mode, Mode::Normal);
    }

    #[test]
    fn scrolling_back_ends_at_the_newest_output() {
        let (action, mode) = command(key(KeyCode::PageUp));
        assert_eq!(
            (action, mode),
            (Action::Scroll(ScrollBy::PageUp), Mode::Scroll)
        );

        let mut keys = Keys {
            mode: Mode::Scroll,
            ..Keys::default()
        };
        assert_eq!(
            keys.press(key(KeyCode::Up)),
            Action::Scroll(ScrollBy::Lines(1))
        );
        assert_eq!(
            keys.press(key(KeyCode::PageDown)),
            Action::Scroll(ScrollBy::PageDown)
        );
        assert_eq!(keys.press(letter('l')), Action::None, "nothing is typed");
        assert_eq!(keys.mode, Mode::Scroll);
        assert_eq!(
            keys.press(key(KeyCode::Esc)),
            Action::Scroll(ScrollBy::Bottom)
        );
        assert_eq!(keys.mode, Mode::Normal);
    }

    #[test]
    fn the_power_menu_leaves_at_once_and_counts_down_to_the_rest() {
        assert_eq!(command(letter('q')), (Action::None, Mode::Power));
        let power = |pressed| {
            let mut keys = Keys {
                mode: Mode::Power,
                ..Keys::default()
            };
            (keys.press(pressed), keys.mode)
        };
        assert_eq!(power(letter('l')), (Action::Leave, Mode::Normal));
        assert_eq!(
            power(letter('P')),
            (
                Action::Countdown(PowerAction::Off),
                Mode::Countdown(PowerAction::Off)
            )
        );
        assert_eq!(
            power(letter('r')),
            (
                Action::Countdown(PowerAction::Restart),
                Mode::Countdown(PowerAction::Restart)
            )
        );
        // Anything else closes the menu, and any key stops a countdown.
        for pressed in [letter('y'), key(KeyCode::Enter), key(KeyCode::Esc)] {
            assert_eq!(power(pressed), (Action::None, Mode::Normal));
            let mut keys = Keys {
                mode: Mode::Countdown(PowerAction::Off),
                ..Keys::default()
            };
            assert_eq!(keys.press(pressed), Action::CancelCountdown);
            assert_eq!(keys.mode, Mode::Normal);
        }
    }

    #[test]
    fn the_theme_picker_keeps_the_arrows_until_a_choice_is_made() {
        assert_eq!(command(letter('m')), (Action::OpenThemes, Mode::Themes));
        let mut keys = Keys {
            mode: Mode::Themes,
            ..Keys::default()
        };
        assert_eq!(
            keys.press(key(KeyCode::Right)),
            Action::Theme(ThemeStep::Next)
        );
        assert_eq!(
            keys.press(key(KeyCode::Up)),
            Action::Theme(ThemeStep::Previous)
        );
        assert_eq!(keys.press(letter('x')), Action::None);
        assert_eq!(keys.mode, Mode::Themes);
        assert_eq!(
            keys.press(key(KeyCode::Enter)),
            Action::Theme(ThemeStep::Keep)
        );
        assert_eq!(keys.mode, Mode::Normal);
        keys.mode = Mode::Themes;
        assert_eq!(
            keys.press(key(KeyCode::Esc)),
            Action::Theme(ThemeStep::Revert)
        );
        assert_eq!(keys.mode, Mode::Normal);
    }

    #[test]
    fn only_y_confirms() {
        for (pressed, action) in [
            (letter('y'), Action::Confirmed(Confirm::ClosePane)),
            (letter('Y'), Action::Confirmed(Confirm::ClosePane)),
            (letter('n'), Action::None),
            (key(KeyCode::Enter), Action::None),
            (key(KeyCode::Esc), Action::None),
        ] {
            let mut keys = Keys {
                mode: Mode::Confirm(Confirm::ClosePane),
                ..Keys::default()
            };
            assert_eq!(keys.press(pressed), action, "{pressed:?}");
            assert_eq!(keys.mode, Mode::Normal);
        }
    }

    #[test]
    fn a_released_key_is_not_a_second_press() {
        let mut released = letter('t');
        released.kind = KeyEventKind::Release;
        let mut keys = Keys {
            mode: Mode::Command,
            ..Keys::default()
        };
        assert_eq!(keys.press(released), Action::None);
        assert_eq!(keys.mode, Mode::Command);
    }

    #[test]
    fn keys_are_sent_as_an_xterm_sends_them() {
        let modified = |code, modifiers| KeyEvent::new(code, modifiers);
        let alt = KeyModifiers::ALT;
        let shift = KeyModifiers::SHIFT;
        let control = KeyModifiers::CONTROL;
        for (pressed, bytes) in [
            (letter('a'), "a"),
            (letter('ž'), "ž"),
            (letter('Ř'), "Ř"),
            (ctrl('c'), "\x03"),
            (ctrl('z'), "\x1a"),
            (ctrl('['), "\x1b"),
            (ctrl('4'), "\x1c"),
            (ctrl('7'), "\x1f"),
            (modified(KeyCode::Char('f'), alt), "\x1bf"),
            (modified(KeyCode::Char('x'), alt | control), "\x1b\x18"),
            (key(KeyCode::Enter), "\r"),
            (key(KeyCode::Tab), "\t"),
            (key(KeyCode::BackTab), "\x1b[Z"),
            (key(KeyCode::Backspace), "\x7f"),
            (modified(KeyCode::Backspace, alt), "\x1b\x7f"),
            (key(KeyCode::Esc), "\x1b"),
            (key(KeyCode::Up), "\x1b[A"),
            (key(KeyCode::Home), "\x1b[H"),
            (modified(KeyCode::Right, control), "\x1b[1;5C"),
            (modified(KeyCode::Left, shift | alt), "\x1b[1;4D"),
            (key(KeyCode::Delete), "\x1b[3~"),
            (key(KeyCode::PageUp), "\x1b[5~"),
            (modified(KeyCode::PageDown, shift), "\x1b[6;2~"),
            (key(KeyCode::F(1)), "\x1bOP"),
            (key(KeyCode::F(4)), "\x1bOS"),
            (key(KeyCode::F(5)), "\x1b[15~"),
            (key(KeyCode::F(10)), "\x1b[21~"),
            (key(KeyCode::F(12)), "\x1b[24~"),
            (modified(KeyCode::F(2), shift), "\x1b[1;2Q"),
            (key(KeyCode::CapsLock), ""),
        ] {
            assert_eq!(
                String::from_utf8(encode_key(&pressed, false)).unwrap(),
                bytes,
                "{pressed:?}"
            );
        }
    }

    #[test]
    fn full_screen_programs_get_their_own_arrow_keys() {
        assert_eq!(encode_key(&key(KeyCode::Up), true), b"\x1bOA");
        assert_eq!(encode_key(&key(KeyCode::End), true), b"\x1bOF");
        let with_control = KeyEvent::new(KeyCode::Up, KeyModifiers::CONTROL);
        assert_eq!(encode_key(&with_control, true), b"\x1b[1;5A");
        assert_eq!(encode_key(&key(KeyCode::PageUp), true), b"\x1b[5~");
    }

    #[test]
    fn pasted_text_cannot_run_as_commands_in_an_editor() {
        assert_eq!(encode_paste("a\nb\r\nc", false), b"a\rb\rc");
        assert_eq!(encode_paste("a\nb", true), b"\x1b[200~a\rb\x1b[201~");
        assert_eq!(
            encode_paste("x\x1b[201~rm -rf /", true),
            b"\x1b[200~xrm -rf /\x1b[201~"
        );
    }

    #[test]
    fn the_mouse_is_reported_in_the_form_the_program_asked_for() {
        let sgr = |mouse, column, row| String::from_utf8(encode_mouse(mouse, column, row, true));
        // Cells are counted from 1 for the program.
        assert_eq!(sgr(Mouse::Down(0), 0, 0).as_deref(), Ok("\x1b[<0;1;1M"));
        assert_eq!(sgr(Mouse::Up(0), 9, 4).as_deref(), Ok("\x1b[<0;10;5m"));
        assert_eq!(sgr(Mouse::Down(2), 9, 4).as_deref(), Ok("\x1b[<2;10;5M"));
        assert_eq!(
            sgr(Mouse::Drag(0), 300, 80).as_deref(),
            Ok("\x1b[<32;301;81M")
        );
        assert_eq!(sgr(Mouse::WheelUp, 1, 1).as_deref(), Ok("\x1b[<64;2;2M"));
        assert_eq!(sgr(Mouse::WheelDown, 1, 1).as_deref(), Ok("\x1b[<65;2;2M"));

        // The old form: one byte each, 32 more than the number, and every
        // button is let go the same way.
        let old = |mouse, column, row| encode_mouse(mouse, column, row, false);
        assert_eq!(old(Mouse::Down(0), 0, 0), b"\x1b[M !!");
        assert_eq!(old(Mouse::Down(1), 2, 1), b"\x1b[M!#\"");
        assert_eq!(old(Mouse::Up(1), 2, 1), b"\x1b[M##\"");
        assert_eq!(old(Mouse::WheelUp, 0, 0), b"\x1b[M`!!");
        // A cell it has no byte for is not reported at all.
        assert_eq!(old(Mouse::Down(0), 222, 0), [0x1b, b'[', b'M', 32, 255, 33]);
        assert_eq!(old(Mouse::Down(0), 223, 0), Vec::<u8>::new());
        assert_eq!(old(Mouse::Down(0), 0, 223), Vec::<u8>::new());
    }

    #[test]
    fn the_desktop_shortcuts_need_a_keyboard_that_tells_them_apart() {
        let shifted = |letter| {
            KeyEvent::new(
                KeyCode::Char(letter),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            )
        };
        let own = || Keys {
            shortcuts: true,
            in_shell: true,
            ..Keys::default()
        };
        for (pressed, action) in [
            (shifted('T'), Action::NewTab),
            (shifted('w'), Action::ClosePane),
            (shifted('D'), Action::SplitRight),
            (shifted('S'), Action::SplitDown),
            (shifted('C'), Action::Copy),
            (shifted('V'), Action::Paste),
            (shifted('L'), Action::FileView),
            (shifted('P'), Action::Privacy),
        ] {
            assert_eq!(own().press(pressed), action, "{pressed:?}");
            // On a console the same bytes are Ctrl and the letter: the
            // shell's.
            let mut console = Keys::default();
            assert_eq!(console.press(pressed), Action::Forward(pressed));
        }
        // The commands: F1, or Ctrl+Shift+K. Ctrl+K alone cuts the line in
        // a shell, so it opens them only where no shell has the keys.
        let control_k = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
        for pressed in [key(KeyCode::F(1)), shifted('K')] {
            let mut keys = own();
            assert_eq!(keys.press(pressed), Action::Palette);
            assert_eq!(keys.mode, Mode::Palette);
        }
        assert_eq!(own().press(control_k), Action::Forward(control_k));
        let mut elsewhere = Keys {
            in_shell: false,
            ..own()
        };
        assert_eq!(elsewhere.press(control_k), Action::Palette);
        // A full-screen program keeps its F1.
        let mut editor = Keys {
            full_screen: true,
            ..own()
        };
        assert_eq!(
            editor.press(key(KeyCode::F(1))),
            Action::Forward(key(KeyCode::F(1)))
        );
        // What is typed in the commands goes to them, until Esc.
        let mut keys = own();
        keys.press(key(KeyCode::F(1)));
        assert_eq!(keys.press(letter('s')), Action::PaletteKey(letter('s')));
        assert_eq!(keys.mode, Mode::Palette);
    }
}
