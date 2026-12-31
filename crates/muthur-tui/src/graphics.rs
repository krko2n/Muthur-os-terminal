//! What a screen of pixels shows where a screen of characters makes do with
//! symbols: the globe, smooth charts, the field of dots, icons and frames.
//!
//! The interface only describes these pictures, by the cells they cover. A
//! renderer of pixels draws them over the cells; a terminal is never asked to.
//! Whether there is one is [`Capabilities::pictures`](crate::theme::Capabilities).

use crate::theme::Rgb;
use ratatui_core::backend::Backend;
use ratatui_core::layout::Rect;
use ratatui_crossterm::CrosstermBackend;
use std::io::Write;

/// One picture and the cells it covers.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub area: Rect,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A line through `values` (0 to 1, oldest first) that ends at the right
    /// edge, over a faint fill, with a grid behind it.
    Chart {
        values: Vec<f32>,
        color: Rgb,
    },
    /// Two lines from the same middle: `above` upwards, `below` downwards.
    Mirror {
        above: Vec<f32>,
        below: Vec<f32>,
        color: Rgb,
    },
    /// A field of `columns` by `rows` dots, the first `lit` of them lit.
    Dots {
        columns: u16,
        rows: u16,
        lit: usize,
        color: Rgb,
        unlit: Rgb,
    },
    Globe(Globe),
    Icon {
        icon: Icon,
        color: Rgb,
    },
    /// An outline around the area, for keys and buttons. `fill` is how much
    /// of `color` fills it, 0 to 1.
    Frame {
        color: Rgb,
        fill: f32,
    },
    /// Letters of the ordinary size in the middle of the area, which need
    /// not be the middle of a row: what is written on a key. The arrows are
    /// part of it.
    Label {
        text: String,
        color: Rgb,
    },
    /// Large letters that fill the height of the area, centred.
    Words {
        text: String,
        color: Rgb,
    },
    /// A thin bar filled to `share` (0 to 1).
    Bar {
        share: f32,
        color: Rgb,
        track: Rgb,
    },
    /// A picture in colours, `width` pixels a row, stretched to the area.
    Image {
        width: usize,
        pixels: Vec<Rgb>,
    },
}

/// What a file or folder is, as a small drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Folder,
    /// The way to the folder above.
    Up,
    File,
    /// A sheet with up to three letters on it: TS, JS, MD, CSS, Rs.
    Tagged(&'static str),
    /// Settings: lines of different length.
    Lines,
    Script,
    Markup,
    Image,
    Lock,
    /// The three games.
    Signal,
    Tactics,
    Cards,
}

/// The earth as lines, turned to `turn`.
#[derive(Clone, Debug, PartialEq)]
pub struct Globe {
    /// Rotation about the axis, in radians; 0 has longitude 0 in front.
    pub turn: f32,
    /// How much of the coastlines is drawn yet, 0 to 1: they are drawn in
    /// when the globe first appears.
    pub drawn: f32,
    pub color: Rgb,
    pub marks: Vec<Mark>,
    /// The way the space station came, oldest first, as latitude and
    /// longitude in degrees.
    pub trail: Vec<(f32, f32)>,
    /// The size of the marks swells and shrinks with this, around 1.
    pub pulse: f32,
}

/// The turn of the globe that brings a longitude, in degrees, to the front.
pub fn facing_turn(longitude: f32) -> f32 {
    let around = (longitude + 180.0).to_radians();
    around.cos().atan2(around.sin())
}

/// A point of interest on the globe: a dot with a ring around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Degrees north and east.
    pub latitude: f32,
    pub longitude: f32,
    /// Its size, in sixteenths of the height of a letter.
    pub size: f32,
    /// How far above the ground, as a share of the radius.
    pub height: f32,
    pub color: Rgb,
}

/// The typefaces of the desktop edition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Typeface {
    #[default]
    ShareTech,
    Orbitron,
    Rajdhani,
    Audiowide,
    /// The fixed-width typeface of the system, as on a setup screen.
    Bios,
}

impl Typeface {
    pub const ALL: [Typeface; 5] = [
        Typeface::ShareTech,
        Typeface::Orbitron,
        Typeface::Rajdhani,
        Typeface::Audiowide,
        Typeface::Bios,
    ];

    /// The name in the settings, as in the desktop edition.
    pub fn id(self) -> &'static str {
        match self {
            Typeface::ShareTech => "sharetech",
            Typeface::Orbitron => "orbitron",
            Typeface::Rajdhani => "rajdhani",
            Typeface::Audiowide => "audiowide",
            Typeface::Bios => "bios",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Typeface::ShareTech => "SHARE TECH",
            Typeface::Orbitron => "ORBITRON",
            Typeface::Rajdhani => "RAJDHANI",
            Typeface::Audiowide => "AUDIOWIDE",
            Typeface::Bios => "BIOS FIXED",
        }
    }

    pub fn by_id(id: &str) -> Option<Typeface> {
        Typeface::ALL.into_iter().find(|face| face.id() == id)
    }
}

/// The shape of the cursor in a shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

/// How the renderer draws, apart from what is in the cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub typeface: Typeface,
    /// Height of the letters in pixels; `None` is what suits the screen.
    pub letter: Option<u8>,
    /// Light around what is lit, the lines of a tube screen and its dark
    /// corners. Off in performance mode.
    pub effects: bool,
    /// Stronger contrast, as the desktop edition's cinematic mode.
    pub contrast: bool,
    pub cursor: CursorShape,
    /// The theme colour, for the mouse pointer.
    pub accent: Rgb,
    /// The keyboard layout, for a renderer that reads the keys itself.
    pub keyboard: &'static str,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            typeface: Typeface::default(),
            letter: None,
            effects: false,
            contrast: false,
            cursor: CursorShape::default(),
            accent: crate::theme::MOTHER.accent,
            keyboard: "en-US",
        }
    }
}

/// A screen that may show more than cells. A terminal shows cells only and
/// leaves both calls alone.
pub trait Surface: Backend {
    /// Called before a frame: the look may have changed, and with it the
    /// number of cells.
    fn prepare(&mut self, _look: &Look) {}

    /// The pictures of the frame that was just drawn; they replace those of
    /// the frame before.
    fn show(&mut self, _pictures: Vec<Picture>) {}
}

impl<W: Write> Surface for CrosstermBackend<W> {}

/// The cells `inner` leaves of `area` when it is `margin` cells away from
/// every edge, or nothing.
pub fn inset(area: Rect, horizontal: u16, vertical: u16) -> Rect {
    if area.width <= horizontal * 2 || area.height <= vertical * 2 {
        return Rect::default();
    }
    Rect::new(
        area.x + horizontal,
        area.y + vertical,
        area.width - horizontal * 2,
        area.height - vertical * 2,
    )
}
