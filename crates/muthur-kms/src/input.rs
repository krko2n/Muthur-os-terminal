//! The keyboard and the mouse, read from the kernel's input devices
//! (`/dev/input/event*`) instead of from the console.
//!
//! The console only passes on characters. The devices say which key went down
//! and when it came up, and they are the only place a mouse, a touchpad or a
//! touch screen can be read without a display server. Which character a key
//! stands for comes from the keyboard layout chosen in MUTHUR's settings, the
//! same tables the keyboard on the screen uses.
//!
//! Two parts: [`Hands`] turns what the devices report into the events the
//! interface understands and touches nothing, so that it can be tested; the
//! [`Reader`] opens the devices and waits for them.

use muthur_tui::keyboard::{self, Layout, Modifiers};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

// Types and codes of <linux/input-event-codes.h>.
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const REL_WHEEL: u16 = 8;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;
const BTN_JOYSTICK: u16 = 0x120;
const BTN_TOOL_PEN: u16 = 0x140;
const BTN_TOOL_FINGER: u16 = 0x145;
const BTN_TOUCH: u16 = 0x14a;
const BTN_TOOL_DOUBLETAP: u16 = 0x14d;
const INPUT_PROP_DIRECT: usize = 1;

/// A tap on a touchpad is a touch this short that hardly moved.
const TAP: Duration = Duration::from_millis(200);
/// New devices are looked for this often: a keyboard that is plugged in.
const LOOK_AGAIN: Duration = Duration::from_secs(2);

/// Where the mouse pointer is, in pixels of the screen. Shared between the
/// thread that reads the mouse and the one that draws.
#[derive(Debug, Default)]
pub struct Pointer(AtomicU64);

impl Pointer {
    const SHOWN: u64 = 1 << 63;

    pub fn set(&self, x: usize, y: usize) {
        let packed = ((x as u64 & 0x7fff_ffff) << 32) | (y as u64 & 0xffff_ffff);
        self.0.store(packed | Self::SHOWN, Ordering::Relaxed);
    }

    /// `None` until the mouse first moved: a machine without one shows none.
    pub fn get(&self) -> Option<(usize, usize)> {
        let packed = self.0.load(Ordering::Relaxed);
        (packed & Self::SHOWN != 0).then_some((
            ((packed >> 32) & 0x7fff_ffff) as usize,
            (packed & 0xffff_ffff) as usize,
        ))
    }
}

/// The screen as the reader of the mouse has to know it: its size in pixels
/// and where its cells are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub size: (usize, usize),
    /// The top left corner of the first cell.
    pub origin: (usize, usize),
    pub cell: (usize, usize),
    pub cells: (u16, u16),
}

impl Grid {
    /// The cell under a pixel; the nearest one for a pixel beside them all.
    pub fn cell_at(&self, x: usize, y: usize) -> (u16, u16) {
        let column = x.saturating_sub(self.origin.0) / self.cell.0.max(1);
        let row = y.saturating_sub(self.origin.1) / self.cell.1.max(1);
        (
            column.min(usize::from(self.cells.0.max(1)) - 1) as u16,
            row.min(usize::from(self.cells.1.max(1)) - 1) as u16,
        )
    }
}

/// What the side that draws and the side that reads share.
#[derive(Debug)]
pub struct Desk {
    pub pointer: Pointer,
    grid: Mutex<Grid>,
    /// The keyboard layout chosen in the settings.
    layout: Mutex<&'static str>,
}

impl Desk {
    pub fn new(grid: Grid) -> Desk {
        Desk {
            pointer: Pointer::default(),
            grid: Mutex::new(grid),
            layout: Mutex::new("en-US"),
        }
    }

    pub fn grid(&self) -> Grid {
        *self
            .grid
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set_grid(&self, grid: Grid) {
        *self
            .grid
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = grid;
    }

    pub fn layout(&self) -> &'static str {
        *self
            .layout
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set_layout(&self, layout: &'static str) {
        *self
            .layout
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = layout;
    }
}

/// The place of a key, as browsers and the layouts name it, for the number
/// the kernel gives it.
fn place(code: u16) -> Option<&'static str> {
    const ROWS: [(u16, &[&str]); 5] = [
        (
            1,
            &[
                "Escape",
                "Digit1",
                "Digit2",
                "Digit3",
                "Digit4",
                "Digit5",
                "Digit6",
                "Digit7",
                "Digit8",
                "Digit9",
                "Digit0",
                "Minus",
                "Equal",
                "Backspace",
                "Tab",
                "KeyQ",
                "KeyW",
                "KeyE",
                "KeyR",
                "KeyT",
                "KeyY",
                "KeyU",
                "KeyI",
                "KeyO",
                "KeyP",
                "BracketLeft",
                "BracketRight",
                "Enter",
                "ControlLeft",
                "KeyA",
                "KeyS",
                "KeyD",
                "KeyF",
                "KeyG",
                "KeyH",
                "KeyJ",
                "KeyK",
                "KeyL",
                "Semicolon",
                "Quote",
                "Backquote",
                "ShiftLeft",
                "Backslash",
                "KeyZ",
                "KeyX",
                "KeyC",
                "KeyV",
                "KeyB",
                "KeyN",
                "KeyM",
                "Comma",
                "Period",
                "Slash",
                "ShiftRight",
            ],
        ),
        (56, &["AltLeft", "Space", "CapsLock"]),
        (86, &["IntlBackslash"]),
        (89, &["IntlRo"]),
        (125, &["MetaLeft", "MetaRight"]),
    ];
    match code {
        97 => return Some("ControlRight"),
        100 => return Some("AltRight"),
        103 => return Some("ArrowUp"),
        105 => return Some("ArrowLeft"),
        106 => return Some("ArrowRight"),
        108 => return Some("ArrowDown"),
        _ => {}
    }
    ROWS.iter()
        .find_map(|(first, names)| names.get(usize::from(code.checked_sub(*first)?)).copied())
}

/// Keys that mean the same on every layout.
fn fixed(code: u16) -> Option<KeyCode> {
    Some(match code {
        59..=68 => KeyCode::F((code - 58) as u8),
        87 => KeyCode::F(11),
        88 => KeyCode::F(12),
        96 => KeyCode::Enter,
        102 => KeyCode::Home,
        104 => KeyCode::PageUp,
        107 => KeyCode::End,
        109 => KeyCode::PageDown,
        110 => KeyCode::Insert,
        111 => KeyCode::Delete,
        // The number block, as with Num Lock on.
        55 => KeyCode::Char('*'),
        71 => KeyCode::Char('7'),
        72 => KeyCode::Char('8'),
        73 => KeyCode::Char('9'),
        74 => KeyCode::Char('-'),
        75 => KeyCode::Char('4'),
        76 => KeyCode::Char('5'),
        77 => KeyCode::Char('6'),
        78 => KeyCode::Char('+'),
        79 => KeyCode::Char('1'),
        80 => KeyCode::Char('2'),
        81 => KeyCode::Char('3'),
        82 => KeyCode::Char('0'),
        83 => KeyCode::Char('.'),
        98 => KeyCode::Char('/'),
        _ => return None,
    })
}

/// What kind of device reports: it decides what its numbers mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A keyboard or a mouse: keys, buttons, movement in steps.
    Plain,
    /// A tablet or a touch screen: positions on the screen, between the
    /// lowest and the highest number of each direction.
    Screen { x: (i32, i32), y: (i32, i32) },
    /// A touchpad: positions on the pad, which move the pointer by as much
    /// as the finger moved.
    Pad { x: (i32, i32), y: (i32, i32) },
}

/// One report of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

/// What a set of reports leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    Event(Event),
    /// Ctrl+Alt+F`n`: the user wants console `n`.
    Console(u8),
}

/// A finger on a touchpad.
#[derive(Clone, Copy, Debug)]
struct Touch {
    since: Instant,
    /// Where it was at the report before; `None` right after it came down
    /// or the number of fingers changed.
    last: Option<(i32, i32)>,
    /// How far it went, in thousandths of the pad.
    moved: u32,
    /// Two fingers are on the pad now.
    two: bool,
    /// Two fingers were on it at some time: lifting them is no tap.
    was_two: bool,
    /// What is left of a two-finger slide that was not a whole step yet.
    slide: f64,
}

/// The state of keyboard and mouse: which modifiers are held, where the
/// pointer is, which buttons are down.
#[derive(Debug)]
pub struct Hands {
    shift: [bool; 2],
    ctrl: [bool; 2],
    alt: bool,
    altgr: bool,
    caps: bool,
    at: (f64, f64),
    /// The buttons that are down: left, middle, right.
    buttons: [bool; 3],
    touch: Option<Touch>,
}

impl Hands {
    /// Nothing held, the pointer in the middle of the screen.
    pub fn new(grid: &Grid) -> Hands {
        Hands {
            shift: [false; 2],
            ctrl: [false; 2],
            alt: false,
            altgr: false,
            caps: false,
            at: (grid.size.0 as f64 / 2.0, grid.size.1 as f64 / 2.0),
            buttons: [false; 3],
            touch: None,
        }
    }

    /// Forgets what was held: after another console had the keyboard, the
    /// keys that were let go there were not reported here.
    pub fn let_go(&mut self) {
        self.shift = [false; 2];
        self.ctrl = [false; 2];
        self.alt = false;
        self.altgr = false;
        self.buttons = [false; 3];
        self.touch = None;
    }

    pub fn pointer(&self) -> (usize, usize) {
        (self.at.0 as usize, self.at.1 as usize)
    }

    fn held(&self, layout: &Layout) -> Modifiers {
        // The right Alt key is the third level where the layout has one,
        // and a second Alt key where it has not.
        let third = layout.rows.iter().flatten().any(|key| key.altgr.is_some());
        Modifiers {
            shift: self.shift[0] || self.shift[1],
            caps: self.caps,
            ctrl: self.ctrl[0] || self.ctrl[1],
            alt: self.alt || (self.altgr && !third),
            altgr: self.altgr && third,
        }
    }

    fn key(&mut self, code: u16, value: i32, layout: &Layout, out: &mut Vec<Out>) {
        let down = value != 0;
        match code {
            42 => self.shift[0] = down,
            54 => self.shift[1] = down,
            29 => self.ctrl[0] = down,
            97 => self.ctrl[1] = down,
            56 => self.alt = down,
            100 => self.altgr = down,
            // Caps Lock switches when it goes down, not while it repeats.
            58 if value == 1 => self.caps = !self.caps,
            _ => {}
        }
        if !down {
            return;
        }
        let held = self.held(layout);
        if let Some(named) = fixed(code) {
            if let (KeyCode::F(number), true, true) = (named, held.ctrl, self.alt) {
                out.push(Out::Console(number));
                return;
            }
            let mut modifiers = KeyModifiers::NONE;
            modifiers.set(KeyModifiers::SHIFT, held.shift);
            modifiers.set(KeyModifiers::CONTROL, held.ctrl);
            modifiers.set(KeyModifiers::ALT, held.alt);
            out.push(Out::Event(Event::Key(KeyEvent::new(named, modifiers))));
            return;
        }
        let typed = place(code)
            .and_then(|place| layout.key(place))
            .and_then(|key| keyboard::key_event(key, held, false));
        // A layout shows no Escape key in some of its files; the key is
        // there all the same.
        let typed = typed.or((code == 1).then(|| KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        if let Some(typed) = typed {
            out.push(Out::Event(Event::Key(typed)));
        }
    }

    fn mouse(&self, kind: MouseEventKind, grid: &Grid, layout: &Layout) -> Out {
        let (x, y) = self.pointer();
        let (column, row) = grid.cell_at(x, y);
        let held = self.held(layout);
        let mut modifiers = KeyModifiers::NONE;
        modifiers.set(KeyModifiers::SHIFT, held.shift);
        modifiers.set(KeyModifiers::CONTROL, held.ctrl);
        modifiers.set(KeyModifiers::ALT, held.alt);
        Out::Event(Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers,
        }))
    }

    /// Moves the pointer to a place, kept on the screen, and says so.
    fn move_to(&mut self, x: f64, y: f64, grid: &Grid, layout: &Layout, out: &mut Vec<Out>) {
        let limit = |at: f64, size: usize| at.clamp(0.0, size.saturating_sub(1) as f64);
        let to = (limit(x, grid.size.0), limit(y, grid.size.1));
        if to == self.at {
            return;
        }
        self.at = to;
        const BUTTONS: [MouseButton; 3] =
            [MouseButton::Left, MouseButton::Middle, MouseButton::Right];
        let kind = match self.buttons.iter().position(|down| *down) {
            Some(held) => MouseEventKind::Drag(BUTTONS[held]),
            None => MouseEventKind::Moved,
        };
        out.push(self.mouse(kind, grid, layout));
    }

    fn button(
        &mut self,
        number: usize,
        down: bool,
        grid: &Grid,
        layout: &Layout,
        out: &mut Vec<Out>,
    ) {
        const BUTTONS: [MouseButton; 3] =
            [MouseButton::Left, MouseButton::Middle, MouseButton::Right];
        if self.buttons[number] == down {
            return;
        }
        self.buttons[number] = down;
        let kind = if down {
            MouseEventKind::Down(BUTTONS[number])
        } else {
            MouseEventKind::Up(BUTTONS[number])
        };
        out.push(self.mouse(kind, grid, layout));
    }

    fn wheel(&self, steps: i32, grid: &Grid, layout: &Layout, out: &mut Vec<Out>) {
        let kind = if steps > 0 {
            MouseEventKind::ScrollUp
        } else {
            MouseEventKind::ScrollDown
        };
        for _ in 0..steps.unsigned_abs().min(20) {
            out.push(self.mouse(kind, grid, layout));
        }
    }

    /// What one set of reports of a device means: everything it sent up to
    /// its mark that the set is complete. A device may name its buttons
    /// before the movement that belongs to them, so the movement is taken
    /// first.
    pub fn take(
        &mut self,
        kind: Kind,
        reports: &[Report],
        grid: &Grid,
        layout: &Layout,
        now: Instant,
    ) -> Vec<Out> {
        let mut out = Vec::new();
        let value_of = |wanted: u16, code: u16| {
            reports
                .iter()
                .rev()
                .find(|report| report.kind == wanted && report.code == code)
                .map(|report| report.value)
        };
        let sum_of = |code: u16| -> i32 {
            reports
                .iter()
                .filter(|report| report.kind == EV_REL && report.code == code)
                .map(|report| report.value)
                .sum()
        };

        // Movement in steps: a mouse. A fast move goes further than its
        // steps, as people expect of a pointer.
        let (dx, dy) = (f64::from(sum_of(REL_X)), f64::from(sum_of(REL_Y)));
        if (dx, dy) != (0.0, 0.0) {
            let speed = 1.0 + (dx.hypot(dy) / 12.0).min(2.0);
            let (x, y) = (self.at.0 + dx * speed, self.at.1 + dy * speed);
            self.move_to(x, y, grid, layout, &mut out);
        }
        let position = (value_of(EV_ABS, ABS_X), value_of(EV_ABS, ABS_Y));
        match kind {
            Kind::Plain => {}
            Kind::Screen { x, y } => {
                let scaled = |value: i32, (low, high): (i32, i32), size: usize| {
                    let part = f64::from(value - low) / f64::from((high - low).max(1));
                    part * size.saturating_sub(1) as f64
                };
                if position != (None, None) {
                    let to_x = position
                        .0
                        .map_or(self.at.0, |at| scaled(at, x, grid.size.0));
                    let to_y = position
                        .1
                        .map_or(self.at.1, |at| scaled(at, y, grid.size.1));
                    self.move_to(to_x, to_y, grid, layout, &mut out);
                }
                // A finger or a pen on the screen is the left button.
                if let Some(touch) = value_of(EV_KEY, BTN_TOUCH) {
                    self.button(0, touch != 0, grid, layout, &mut out);
                }
            }
            Kind::Pad { x, y } => self.pad((x, y), reports, grid, layout, now, &mut out),
        }
        for report in reports.iter().filter(|report| report.kind == EV_KEY) {
            match report.code {
                BTN_LEFT => self.button(0, report.value != 0, grid, layout, &mut out),
                BTN_MIDDLE => self.button(1, report.value != 0, grid, layout, &mut out),
                BTN_RIGHT => self.button(2, report.value != 0, grid, layout, &mut out),
                code if code < 0x100 => self.key(code, report.value, layout, &mut out),
                _ => {}
            }
        }
        let wheel = sum_of(REL_WHEEL);
        if wheel != 0 {
            self.wheel(wheel, grid, layout, &mut out);
        }
        out
    }

    /// A touchpad: one finger moves the pointer, a short touch is a click,
    /// two fingers turn the wheel.
    fn pad(
        &mut self,
        (x, y): ((i32, i32), (i32, i32)),
        reports: &[Report],
        grid: &Grid,
        layout: &Layout,
        now: Instant,
        out: &mut Vec<Out>,
    ) {
        let last = |code: u16, kind: u16| {
            reports
                .iter()
                .rev()
                .find(|report| report.kind == kind && report.code == code)
                .map(|report| report.value)
        };
        let width = f64::from((x.1 - x.0).max(1));
        let two = last(BTN_TOOL_DOUBLETAP, EV_KEY);
        let one = last(BTN_TOOL_FINGER, EV_KEY);
        match last(BTN_TOUCH, EV_KEY) {
            Some(0) => {
                if let Some(touch) = self.touch.take() {
                    let short = now.saturating_duration_since(touch.since) < TAP;
                    if short && touch.moved < 15 && !touch.was_two {
                        self.button(0, true, grid, layout, out);
                        self.button(0, false, grid, layout, out);
                    }
                }
                return;
            }
            Some(_) => {
                self.touch = Some(Touch {
                    since: now,
                    last: None,
                    moved: 0,
                    two: false,
                    was_two: false,
                    slide: 0.0,
                });
            }
            None => {}
        }
        let Some(touch) = &mut self.touch else {
            return;
        };
        // With another number of fingers the position jumps to another
        // finger: that is no movement.
        if two.is_some() || one.is_some() {
            touch.last = None;
        }
        if let Some(two) = two {
            touch.two = two == 1;
            touch.was_two = touch.was_two || touch.two;
        }
        let sliding = touch.two;
        let (Some(at_x), Some(at_y)) = (
            last(ABS_X, EV_ABS).or(touch.last.map(|(x, _)| x)),
            last(ABS_Y, EV_ABS).or(touch.last.map(|(_, y)| y)),
        ) else {
            return;
        };
        let Some((before_x, before_y)) = touch.last.replace((at_x, at_y)) else {
            return;
        };
        let (dx, dy) = (f64::from(at_x - before_x), f64::from(at_y - before_y));
        touch.moved += (dx.hypot(dy) / width * 1000.0) as u32;
        if sliding {
            // A twentieth of the pad's height is one step of the wheel.
            let height = f64::from((y.1 - y.0).max(1));
            touch.slide += dy / height * 20.0;
            let steps = touch.slide.trunc();
            touch.slide -= steps;
            if steps != 0.0 {
                // Fingers that go down read on, as the wheel does when
                // it is turned towards the hand.
                self.wheel(-(steps as i32), grid, layout, out);
            }
            return;
        }
        // The finger crossing the pad takes the pointer a little further
        // than across the screen; both directions use the same measure.
        let scale = grid.size.0 as f64 / width * 1.2;
        let (to_x, to_y) = (self.at.0 + dx * scale, self.at.1 + dy * scale);
        self.move_to(to_x, to_y, grid, layout, out);
    }
}

// ---- the devices -------------------------------------------------------------

/// The number of an `ioctl` that reads `size` bytes: `_IOC(_IOC_READ, 'E',
/// number, size)` of <linux/input.h>.
const fn reads(number: u64, size: usize) -> libc::c_ulong {
    ((2u64 << 30) | ((size as u64) << 16) | ((b'E' as u64) << 8) | number) as libc::c_ulong
}

/// `struct input_absinfo`.
#[repr(C)]
#[derive(Default)]
struct Range {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

struct Device {
    path: String,
    file: File,
    kind: Kind,
    /// It has an Escape key.
    keyboard: bool,
    /// The reports since the last complete set.
    reports: Vec<Report>,
}

fn bit(bits: &[u8], number: usize) -> bool {
    bits.get(number / 8)
        .is_some_and(|byte| byte & (1 << (number % 8)) != 0)
}

impl Device {
    /// The bits the device answers for `number`: which kinds of report it
    /// has (0), or which codes of one kind (0x20 + kind), or its properties
    /// (0x09).
    fn bits(file: &File, number: u64) -> [u8; 96] {
        let mut bits = [0u8; 96];
        // SAFETY: the call writes at most as many bytes as its number says,
        // the size of the array the pointer points to.
        unsafe {
            libc::ioctl(
                file.as_raw_fd(),
                reads(number, bits.len()),
                bits.as_mut_ptr(),
            );
        }
        bits
    }

    fn range(file: &File, axis: u16) -> Option<(i32, i32)> {
        let mut range = Range::default();
        let number = reads(0x40 + u64::from(axis), std::mem::size_of::<Range>());
        // SAFETY: the call writes one `struct input_absinfo` through the
        // pointer, which points to one.
        let answered = unsafe { libc::ioctl(file.as_raw_fd(), number, &mut range) } == 0;
        (answered && range.maximum > range.minimum).then_some((range.minimum, range.maximum))
    }

    /// Opens a device, if it is one the interface has a use for.
    fn open(path: &str) -> io::Result<Option<Device>> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(path)?;
        let kinds = Self::bits(&file, 0x20);
        let keys = Self::bits(&file, 0x20 + u64::from(EV_KEY));
        let has_key = |code: u16| bit(&keys, usize::from(code));
        let positions = bit(&kinds, usize::from(EV_ABS))
            .then(|| Some((Self::range(&file, ABS_X)?, Self::range(&file, ABS_Y)?)))
            .flatten();
        // A game controller has positions too, but no pointer.
        let points = has_key(BTN_LEFT) || has_key(BTN_TOUCH) || has_key(BTN_TOOL_PEN);
        let kind = match positions {
            Some((x, y)) if points && !has_key(BTN_JOYSTICK) => {
                let direct = bit(&Self::bits(&file, 0x09), INPUT_PROP_DIRECT);
                if has_key(BTN_TOOL_FINGER) && !direct {
                    Kind::Pad { x, y }
                } else {
                    Kind::Screen { x, y }
                }
            }
            Some(_) => return Ok(None),
            None => Kind::Plain,
        };
        // Escape or the left button: a keyboard or a mouse. A power button
        // or a lid switch is neither.
        let useful = has_key(1) || has_key(BTN_LEFT) || kind != Kind::Plain;
        Ok(useful.then(|| Device {
            path: path.to_string(),
            file,
            kind,
            keyboard: has_key(1),
            reports: Vec::new(),
        }))
    }
}

/// What the devices are that would be read, one line each, for the user.
pub fn devices() -> Vec<String> {
    let mut lines = Vec::new();
    for path in device_paths() {
        match Device::open(&path) {
            Ok(Some(device)) => {
                let mut name = [0u8; 80];
                // SAFETY: the call writes at most as many bytes as its
                // number says, the size of the array.
                unsafe {
                    libc::ioctl(
                        device.file.as_raw_fd(),
                        reads(0x06, name.len()),
                        name.as_mut_ptr(),
                    );
                }
                let end = name
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(name.len());
                let name = String::from_utf8_lossy(&name[..end]).into_owned();
                let keys = Device::bits(&device.file, 0x20 + u64::from(EV_KEY));
                let kind = match device.kind {
                    Kind::Pad { .. } => "touchpad",
                    Kind::Screen { .. } => "tablet or touch screen",
                    Kind::Plain if bit(&keys, 1) && bit(&keys, usize::from(BTN_LEFT)) => {
                        "keyboard and mouse"
                    }
                    Kind::Plain if bit(&keys, 1) => "keyboard",
                    Kind::Plain => "mouse",
                };
                lines.push(format!("{path}: {kind} ({name})"));
            }
            Ok(None) => {}
            Err(error) => lines.push(format!("{path}: may not be read ({error})")),
        }
    }
    if lines.is_empty() {
        lines.push("no keyboard or mouse among the input devices".into());
    }
    lines
}

/// The names of the input devices there are now.
fn device_paths() -> Vec<String> {
    let Ok(folder) = std::fs::read_dir("/dev/input") else {
        return Vec::new();
    };
    let mut paths: Vec<String> = folder
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("event"))
        .map(|name| format!("/dev/input/{name}"))
        .collect();
    paths.sort();
    paths
}

/// Reads the keyboards and the mice of the machine.
pub struct Reader {
    devices: Vec<Device>,
    /// Devices that are there but of no use, not to be opened again.
    passed: Vec<String>,
    hands: Hands,
    desk: std::sync::Arc<Desk>,
    waiting: VecDeque<Event>,
    looked: Instant,
    away: Box<dyn Fn() -> bool + Send>,
    was_away: bool,
    switch: Box<dyn Fn(u8) + Send>,
    /// Whether the keys are read here, or left to the console.
    keys: bool,
}

/// Whether the keys can be read from the devices: there is a keyboard among
/// them, and none of the others was refused. An ordinary user may read the
/// mice but not the keyboards (see 70-muthur-pointer.rules), and some mice
/// have keys too: such a mouse must not pass for the keyboard, which would
/// leave the user without one.
fn all_keys(keyboards: usize, refused: bool) -> bool {
    keyboards > 0 && !refused
}

/// Whether the interface gets this event from the devices.
fn wanted(event: &Event, keys: bool) -> bool {
    keys || !matches!(event, Event::Key(_))
}

impl Reader {
    /// Opens the devices that may be read. Where the keyboard is not among
    /// them, [`Reader::has_keys`] says so and the keys have to come from the
    /// console; the mice are read all the same.
    /// `away` says whether another console has the keyboard; `switch` is
    /// called when the user asks for another console.
    pub fn open(
        desk: std::sync::Arc<Desk>,
        away: Box<dyn Fn() -> bool + Send>,
        switch: Box<dyn Fn(u8) + Send>,
    ) -> Reader {
        let mut reader = Reader {
            devices: Vec::new(),
            passed: Vec::new(),
            hands: Hands::new(&desk.grid()),
            desk,
            waiting: VecDeque::new(),
            looked: Instant::now(),
            away,
            was_away: false,
            switch,
            keys: false,
        };
        let refused = reader.look();
        let keyboards = reader.devices.iter().filter(|device| device.keyboard);
        reader.keys = all_keys(keyboards.count(), refused);
        reader
    }

    /// Whether the keys are read from the devices.
    pub fn has_keys(&self) -> bool {
        self.keys
    }

    /// Leaves the keys to the console.
    pub fn leave_keys(&mut self) {
        self.keys = false;
    }

    /// How many devices are read, for the tests on a real machine.
    pub fn count(&self) -> usize {
        self.devices.len()
    }

    /// Opens the devices that are new. Says whether there is one that may not
    /// be opened.
    fn look(&mut self) -> bool {
        self.looked = Instant::now();
        let paths = device_paths();
        self.devices.retain(|device| paths.contains(&device.path));
        self.passed.retain(|path| paths.contains(path));
        let mut refused = false;
        for path in paths {
            let known = self.devices.iter().any(|device| device.path == path);
            if known || self.passed.contains(&path) {
                continue;
            }
            match Device::open(&path) {
                Ok(Some(device)) => self.devices.push(device),
                Ok(None) => self.passed.push(path),
                Err(_) => refused = true,
            }
        }
        refused
    }

    /// Waits for the devices, at most until it is time to look for new ones,
    /// and not long while another console is shown: the return from there
    /// has to be noticed.
    fn wait(&self) {
        let mut waited: Vec<libc::pollfd> = self
            .devices
            .iter()
            .map(|device| libc::pollfd {
                fd: device.file.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        let left = LOOK_AGAIN.saturating_sub(self.looked.elapsed());
        let longest = if self.was_away { 100 } else { 2000 };
        let timeout = left.as_millis().clamp(10, longest) as libc::c_int;
        // SAFETY: poll reads and writes as many entries as it is told
        // there are, and the vector has that many.
        unsafe {
            libc::poll(waited.as_mut_ptr(), waited.len() as libc::nfds_t, timeout);
        }
    }

    /// Reads what the devices have, and turns complete sets into events.
    fn read(&mut self) {
        let away = (self.away)();
        let grid = self.desk.grid();
        if self.was_away && !away {
            self.hands.let_go();
            // Back from another console: the interface draws itself again
            // when it is told its size.
            self.waiting
                .push_back(Event::Resize(grid.cells.0, grid.cells.1));
        }
        self.was_away = away;
        let layout = keyboard::layout(self.desk.layout());
        let now = Instant::now();
        let mut gone = Vec::new();
        for (index, device) in self.devices.iter_mut().enumerate() {
            // `struct input_event`: 16 bytes of time, then kind, code, value.
            let mut bytes = [0u8; 24 * 64];
            loop {
                let read = match device.file.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    // Unplugged.
                    Err(_) => {
                        gone.push(index);
                        break;
                    }
                };
                for event in bytes[..read].as_chunks::<24>().0 {
                    let report = Report {
                        kind: u16::from_ne_bytes([event[16], event[17]]),
                        code: u16::from_ne_bytes([event[18], event[19]]),
                        value: i32::from_ne_bytes([event[20], event[21], event[22], event[23]]),
                    };
                    if report.kind != EV_SYN {
                        device.reports.push(report);
                        continue;
                    }
                    let reports = std::mem::take(&mut device.reports);
                    // What is typed while another console is shown is for
                    // the program there.
                    if away {
                        continue;
                    }
                    for out in self.hands.take(device.kind, &reports, &grid, layout, now) {
                        match out {
                            Out::Event(event) if wanted(&event, self.keys) => {
                                self.waiting.push_back(event);
                            }
                            // The console acts on its own keys itself.
                            Out::Console(number) if self.keys => (self.switch)(number),
                            Out::Event(_) | Out::Console(_) => {}
                        }
                    }
                }
            }
        }
        for index in gone.into_iter().rev() {
            self.devices.remove(index);
        }
        let (x, y) = self.hands.pointer();
        if self.desk.pointer.get().is_some() || !self.waiting.is_empty() {
            let moved = self
                .waiting
                .iter()
                .any(|event| matches!(event, Event::Mouse(_)));
            if moved || self.desk.pointer.get().is_some() {
                self.desk.pointer.set(x, y);
            }
        }
    }

    /// The next key or movement of the mouse. Waits for it.
    pub fn event(&mut self) -> io::Result<Event> {
        loop {
            if let Some(event) = self.waiting.pop_front() {
                return Ok(event);
            }
            if self.looked.elapsed() >= LOOK_AGAIN {
                self.look();
            }
            self.wait();
            self.read();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_with_keys_does_not_pass_for_the_keyboard_that_was_refused() {
        assert!(all_keys(1, false), "root, or a member of the group input");
        assert!(!all_keys(1, true), "a mouse with an Escape key");
        assert!(!all_keys(0, true), "an ordinary user");
        assert!(!all_keys(0, false), "no keyboard is plugged in");
    }

    #[test]
    fn keys_come_from_the_devices_or_the_console_but_never_from_both() {
        let key = Event::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        let mouse = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
        assert!(wanted(&key, true) && wanted(&mouse, true));
        assert!(!wanted(&key, false));
        assert!(wanted(&mouse, false) && wanted(&Event::Resize(80, 25), false));
    }

    const GRID: Grid = Grid {
        size: (1600, 900),
        origin: (0, 2),
        cell: (8, 16),
        cells: (200, 56),
    };

    fn key(code: u16, value: i32) -> Report {
        Report {
            kind: EV_KEY,
            code,
            value,
        }
    }

    fn step(code: u16, value: i32) -> Report {
        Report {
            kind: EV_REL,
            code,
            value,
        }
    }

    fn position(code: u16, value: i32) -> Report {
        Report {
            kind: EV_ABS,
            code,
            value,
        }
    }

    struct Bench {
        hands: Hands,
        layout: &'static Layout,
        now: Instant,
    }

    impl Bench {
        fn new(layout: &str) -> Bench {
            Bench {
                hands: Hands::new(&GRID),
                layout: keyboard::layout(layout),
                now: Instant::now(),
            }
        }

        fn take(&mut self, kind: Kind, reports: &[Report]) -> Vec<Out> {
            self.hands.take(kind, reports, &GRID, self.layout, self.now)
        }

        /// The keys the reports type.
        fn typed(&mut self, reports: &[Report]) -> Vec<(KeyCode, KeyModifiers)> {
            reports
                .iter()
                .flat_map(|report| self.take(Kind::Plain, &[*report]))
                .filter_map(|out| match out {
                    Out::Event(Event::Key(key)) => Some((key.code, key.modifiers)),
                    _ => None,
                })
                .collect()
        }

        fn mice(&mut self, kind: Kind, reports: &[Report]) -> Vec<(MouseEventKind, u16, u16)> {
            self.take(kind, reports)
                .into_iter()
                .filter_map(|out| match out {
                    Out::Event(Event::Mouse(mouse)) => Some((mouse.kind, mouse.column, mouse.row)),
                    _ => None,
                })
                .collect()
        }
    }

    const NONE: KeyModifiers = KeyModifiers::NONE;

    #[test]
    fn keys_type_what_the_chosen_layout_says() {
        // The key right of Tab, and the one left of Enter's row of digits.
        let mut american = Bench::new("en-US");
        assert_eq!(
            american.typed(&[key(16, 1), key(16, 0), key(21, 1), key(21, 0)]),
            [(KeyCode::Char('q'), NONE), (KeyCode::Char('y'), NONE)]
        );
        let mut french = Bench::new("fr-FR");
        assert_eq!(
            french.typed(&[key(16, 1), key(16, 0)]),
            [(KeyCode::Char('a'), NONE)]
        );
        let mut german = Bench::new("de-DE");
        assert_eq!(
            german.typed(&[key(21, 1), key(21, 0)]),
            [(KeyCode::Char('z'), NONE)]
        );
        // The third level: AltGr and Q is the at sign in Germany.
        assert_eq!(
            german.typed(&[key(100, 1), key(16, 1), key(16, 0), key(100, 0)]),
            [(KeyCode::Char('@'), NONE)]
        );
        // Where the layout has no third level, the right Alt key is Alt.
        assert_eq!(
            american.typed(&[key(100, 1), key(16, 1), key(16, 0), key(100, 0)]),
            [(KeyCode::Char('q'), KeyModifiers::ALT)]
        );
    }

    #[test]
    fn shift_caps_lock_and_control_are_held_as_on_a_keyboard() {
        let mut bench = Bench::new("en-US");
        let shift = KeyModifiers::SHIFT;
        assert_eq!(
            bench.typed(&[
                key(42, 1),
                key(30, 1),
                key(30, 0),
                key(2, 1),
                key(42, 0),
                key(30, 1)
            ]),
            [
                (KeyCode::Char('A'), shift),
                (KeyCode::Char('!'), shift),
                (KeyCode::Char('a'), NONE)
            ]
        );
        // Caps Lock turns letters, not digits, and Shift turns them back.
        assert_eq!(
            bench.typed(&[
                key(58, 1),
                key(58, 0),
                key(30, 1),
                key(2, 1),
                key(54, 1),
                key(30, 1)
            ]),
            [
                (KeyCode::Char('A'), NONE),
                (KeyCode::Char('1'), NONE),
                (KeyCode::Char('a'), shift)
            ]
        );
        let mut bench = Bench::new("en-US");
        // A key that is held repeats; the command key is Ctrl and Space.
        assert_eq!(
            bench.typed(&[key(30, 1), key(30, 2), key(30, 0), key(29, 1), key(57, 1)]),
            [
                (KeyCode::Char('a'), NONE),
                (KeyCode::Char('a'), NONE),
                (KeyCode::Char(' '), KeyModifiers::CONTROL)
            ]
        );
    }

    #[test]
    fn keys_outside_the_layout_keep_their_meaning() {
        let mut bench = Bench::new("fr-FR");
        assert_eq!(
            bench.typed(&[
                key(1, 1),
                key(59, 1),
                key(88, 1),
                key(111, 1),
                key(102, 1),
                key(109, 1),
                key(103, 1),
                key(96, 1),
                key(71, 1),
                key(28, 1),
                key(15, 1),
            ]),
            [
                (KeyCode::Esc, NONE),
                (KeyCode::F(1), NONE),
                (KeyCode::F(12), NONE),
                (KeyCode::Delete, NONE),
                (KeyCode::Home, NONE),
                (KeyCode::PageDown, NONE),
                (KeyCode::Up, NONE),
                (KeyCode::Enter, NONE),
                (KeyCode::Char('7'), NONE),
                (KeyCode::Enter, NONE),
                (KeyCode::Tab, NONE),
            ]
        );
        // A power button (116) and a volume key (115) type nothing.
        assert_eq!(bench.typed(&[key(116, 1), key(115, 1)]), []);
    }

    #[test]
    fn control_alt_and_a_function_key_ask_for_another_console() {
        let mut bench = Bench::new("en-US");
        let mut out = Vec::new();
        for report in [key(29, 1), key(56, 1), key(60, 1)] {
            out.extend(bench.take(Kind::Plain, &[report]));
        }
        assert_eq!(out, [Out::Console(2)]);
        // Without Alt it is the function key itself.
        let mut bench = Bench::new("en-US");
        assert_eq!(
            bench.typed(&[key(29, 1), key(60, 1)]),
            [(KeyCode::F(2), KeyModifiers::CONTROL)]
        );
        // After another console had the keyboard nothing counts as held.
        bench.hands.let_go();
        assert_eq!(bench.typed(&[key(30, 1)]), [(KeyCode::Char('a'), NONE)]);
    }

    #[test]
    fn a_mouse_moves_the_pointer_and_stays_on_the_screen() {
        let mut bench = Bench::new("en-US");
        assert_eq!(bench.hands.pointer(), (800, 450));
        // The cell under the pointer goes with every move.
        let moved = bench.mice(Kind::Plain, &[step(REL_X, 4), step(REL_Y, -3)]);
        let (x, y) = bench.hands.pointer();
        assert!(x > 800 && y < 450, "{x} {y}");
        assert_eq!(
            moved,
            [(MouseEventKind::Moved, (x / 8) as u16, ((y - 2) / 16) as u16)]
        );
        // Far beyond the corner is the corner.
        for _ in 0..40 {
            bench.mice(Kind::Plain, &[step(REL_X, -200), step(REL_Y, -200)]);
        }
        assert_eq!(bench.hands.pointer(), (0, 0));
        assert_eq!(bench.mice(Kind::Plain, &[step(REL_X, -5)]), []);
        for _ in 0..40 {
            bench.mice(Kind::Plain, &[step(REL_X, 200), step(REL_Y, 200)]);
        }
        assert_eq!(bench.hands.pointer(), (1599, 899));
        let click = bench.mice(Kind::Plain, &[key(BTN_LEFT, 1)]);
        assert_eq!(click, [(MouseEventKind::Down(MouseButton::Left), 199, 55)]);
    }

    #[test]
    fn buttons_drags_and_the_wheel_are_reported() {
        let mut bench = Bench::new("en-US");
        // A device may name the button before the move of the same set:
        // the click still lands where the pointer went.
        let pressed = bench.mice(Kind::Plain, &[key(BTN_LEFT, 1), step(REL_X, -8)]);
        assert_eq!(pressed.len(), 2);
        assert_eq!(pressed[0].0, MouseEventKind::Moved);
        assert_eq!(pressed[1].0, MouseEventKind::Down(MouseButton::Left));
        assert_eq!((pressed[0].1, pressed[0].2), (pressed[1].1, pressed[1].2));

        let dragged = bench.mice(Kind::Plain, &[step(REL_Y, 20)]);
        assert_eq!(dragged[0].0, MouseEventKind::Drag(MouseButton::Left));
        let released = bench.mice(Kind::Plain, &[key(BTN_LEFT, 0)]);
        assert_eq!(released[0].0, MouseEventKind::Up(MouseButton::Left));
        // The same button twice is one press.
        assert_eq!(bench.mice(Kind::Plain, &[key(BTN_LEFT, 0)]), []);

        let right = bench.mice(Kind::Plain, &[key(BTN_RIGHT, 1), key(BTN_MIDDLE, 1)]);
        assert_eq!(
            right.iter().map(|event| event.0).collect::<Vec<_>>(),
            [
                MouseEventKind::Down(MouseButton::Right),
                MouseEventKind::Down(MouseButton::Middle)
            ]
        );
        let wheel = bench.mice(Kind::Plain, &[step(REL_WHEEL, 2)]);
        assert_eq!(
            wheel.iter().map(|event| event.0).collect::<Vec<_>>(),
            [MouseEventKind::ScrollUp, MouseEventKind::ScrollUp]
        );
        let wheel = bench.mice(Kind::Plain, &[step(REL_WHEEL, -1)]);
        assert_eq!(wheel[0].0, MouseEventKind::ScrollDown);
    }

    #[test]
    fn a_tablet_puts_the_pointer_where_it_points() {
        let mut bench = Bench::new("en-US");
        let tablet = Kind::Screen {
            x: (0, 32767),
            y: (0, 32767),
        };
        bench.mice(tablet, &[position(ABS_X, 32767), position(ABS_Y, 0)]);
        assert_eq!(bench.hands.pointer(), (1599, 0));
        // One direction alone keeps the other.
        bench.mice(tablet, &[position(ABS_Y, 32767)]);
        assert_eq!(bench.hands.pointer(), (1599, 899));
        bench.mice(tablet, &[position(ABS_X, 16384), position(ABS_Y, 16384)]);
        let (x, y) = bench.hands.pointer();
        assert!(
            (799..=800).contains(&x) && (449..=450).contains(&y),
            "{x} {y}"
        );
        // A finger on a touch screen is the left button, where it touches.
        let touched = bench.mice(
            tablet,
            &[key(BTN_TOUCH, 1), position(ABS_X, 0), position(ABS_Y, 0)],
        );
        assert_eq!(
            touched,
            [
                (MouseEventKind::Moved, 0, 0),
                (MouseEventKind::Down(MouseButton::Left), 0, 0)
            ]
        );
    }

    #[test]
    fn a_touchpad_moves_by_as_much_as_the_finger_and_a_tap_clicks() {
        let mut bench = Bench::new("en-US");
        let pad = Kind::Pad {
            x: (0, 1000),
            y: (0, 600),
        };
        let down = [
            key(BTN_TOUCH, 1),
            key(BTN_TOOL_FINGER, 1),
            position(ABS_X, 900),
            position(ABS_Y, 500),
        ];
        // Where the finger comes down does not matter.
        assert_eq!(bench.mice(pad, &down), []);
        assert_eq!(bench.hands.pointer(), (800, 450));
        let moved = bench.mice(pad, &[position(ABS_X, 800), position(ABS_Y, 450)]);
        assert_eq!(moved.len(), 1);
        // A tenth of the pad to the left: 1.2 tenths of the screen.
        assert_eq!(bench.hands.pointer(), (800 - 192, 450 - 96));
        // Lifted after a move: no click.
        assert_eq!(
            bench.mice(pad, &[key(BTN_TOUCH, 0), key(BTN_TOOL_FINGER, 0)]),
            []
        );

        // A short touch that stays where it is clicks.
        bench.mice(pad, &down);
        bench.now += Duration::from_millis(80);
        let tapped = bench.mice(pad, &[key(BTN_TOUCH, 0), key(BTN_TOOL_FINGER, 0)]);
        assert_eq!(
            tapped.iter().map(|event| event.0).collect::<Vec<_>>(),
            [
                MouseEventKind::Down(MouseButton::Left),
                MouseEventKind::Up(MouseButton::Left)
            ]
        );
        // A long one does not.
        bench.mice(pad, &down);
        bench.now += Duration::from_millis(600);
        assert_eq!(bench.mice(pad, &[key(BTN_TOUCH, 0)]), []);
    }

    #[test]
    fn two_fingers_on_a_touchpad_turn_the_wheel() {
        let mut bench = Bench::new("en-US");
        let pad = Kind::Pad {
            x: (0, 1000),
            y: (0, 600),
        };
        bench.mice(
            pad,
            &[
                key(BTN_TOUCH, 1),
                key(BTN_TOOL_DOUBLETAP, 1),
                position(ABS_X, 500),
                position(ABS_Y, 100),
            ],
        );
        let before = bench.hands.pointer();
        // A tenth of the pad down: two steps, and the pointer stays.
        let slid = bench.mice(pad, &[position(ABS_Y, 160)]);
        assert_eq!(
            slid.iter().map(|event| event.0).collect::<Vec<_>>(),
            [MouseEventKind::ScrollDown, MouseEventKind::ScrollDown]
        );
        assert_eq!(bench.hands.pointer(), before);
        let back = bench.mice(pad, &[position(ABS_Y, 130)]);
        assert_eq!(back[0].0, MouseEventKind::ScrollUp);
        // One finger left on the pad moves the pointer again.
        bench.mice(pad, &[key(BTN_TOOL_DOUBLETAP, 0), key(BTN_TOOL_FINGER, 1)]);
        bench.mice(pad, &[position(ABS_X, 500), position(ABS_Y, 130)]);
        let moved = bench.mice(pad, &[position(ABS_X, 600)]);
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].0, MouseEventKind::Moved);
        assert_eq!(bench.hands.pointer().0, before.0 + 192);
        // Fingers lifted after two were down are no click.
        assert_eq!(
            bench.mice(pad, &[key(BTN_TOUCH, 0), key(BTN_TOOL_DOUBLETAP, 0)]),
            []
        );
    }

    #[test]
    fn the_cell_under_a_pixel_follows_the_grid() {
        assert_eq!(GRID.cell_at(0, 0), (0, 0));
        assert_eq!(GRID.cell_at(7, 17), (0, 0));
        assert_eq!(GRID.cell_at(8, 18), (1, 1));
        assert_eq!(GRID.cell_at(1599, 899), (199, 55));
        // A pixel below the last row belongs to the last row.
        let short = Grid {
            cells: (200, 50),
            ..GRID
        };
        assert_eq!(short.cell_at(1599, 899), (199, 49));
    }

    #[test]
    fn the_pointer_is_not_there_until_it_is_set() {
        let pointer = Pointer::default();
        assert_eq!(pointer.get(), None);
        pointer.set(0, 0);
        assert_eq!(pointer.get(), Some((0, 0)));
        pointer.set(3839, 2159);
        assert_eq!(pointer.get(), Some((3839, 2159)));
    }
}
