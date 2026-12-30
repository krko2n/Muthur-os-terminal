//! Colours and symbols, and what the screen underneath can show.
//!
//! The interface runs in kmscon (24-bit colour, Unicode fonts) and on the
//! plain Linux console, which has 16 colours for text, 8 for backgrounds and a
//! font of at most 512 glyphs. Everything that is drawn goes through a
//! [`Palette`] and a [`Glyphs`] table, so both screens get a readable picture.

use ratatui_core::style::{Color, Modifier, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// This colour mixed with `other`; `share` is how much of this one stays.
    pub fn mixed(self, other: Rgb, share: f32) -> Rgb {
        let mix = |a: u8, b: u8| (f32::from(a) * share + f32::from(b) * (1.0 - share)).round();
        Rgb(
            mix(self.0, other.0) as u8,
            mix(self.1, other.1) as u8,
            mix(self.2, other.2) as u8,
        )
    }

    fn distance(self, other: Rgb) -> u32 {
        // Eyes are most sensitive to green and least to blue.
        let part = |a: u8, b: u8, weight: u32| {
            let difference = u32::from(a.abs_diff(b));
            difference * difference * weight
        };
        part(self.0, other.0, 3) + part(self.1, other.1, 4) + part(self.2, other.2, 2)
    }

    fn brightness(self) -> u32 {
        u32::from(self.0) * 3 + u32::from(self.1) * 6 + u32::from(self.2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorDepth {
    /// The Linux console: 16 colours for text, the 8 dark ones for backgrounds.
    Ansi16,
    Ansi256,
    TrueColor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphSet {
    /// Only what a 512-glyph console font has: lines, full and half blocks.
    Plain,
    Rich,
}

/// What the screen MUTHUR was started on can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub depth: ColorDepth,
    pub glyphs: GlyphSet,
}

impl Capabilities {
    /// Reads the terminal type as the environment describes it. Anything that
    /// is not known to do more gets the picture of the plain console.
    pub fn detect(term: Option<&str>, colorterm: Option<&str>) -> Self {
        let term = term.unwrap_or_default();
        let colorterm = colorterm.unwrap_or_default();
        let console = term.is_empty()
            || term == "dumb"
            || term.starts_with("linux")
            || term.starts_with("vt");
        let depth = if console {
            ColorDepth::Ansi16
        } else if matches!(colorterm, "truecolor" | "24bit") || term.ends_with("-direct") {
            ColorDepth::TrueColor
        } else if term.contains("256color") {
            ColorDepth::Ansi256
        } else {
            ColorDepth::Ansi16
        };
        let glyphs = if console {
            GlyphSet::Plain
        } else {
            GlyphSet::Rich
        };
        Capabilities { depth, glyphs }
    }
}

/// The colours of one MUTHUR theme, as the desktop edition names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub accent: Rgb,
    pub background: Rgb,
    pub text: Rgb,
    pub warn: Rgb,
    pub danger: Rgb,
}

/// MOTHER, the main theme: green on near-black.
pub const MOTHER: Theme = Theme {
    accent: Rgb(0x00, 0xff, 0x41),
    background: Rgb(0x05, 0x08, 0x0d),
    text: Rgb(0xaa, 0xcf, 0xd1),
    warn: Rgb(0xff, 0xb1, 0x3b),
    danger: Rgb(0xff, 0x3b, 0x53),
};

/// What a piece of the interface is, which decides its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Ordinary text and values.
    Text,
    /// Names of values, and anything that should stay in the background.
    Label,
    /// The theme colour: what is active or fine.
    Accent,
    /// Lines, headings and what is inactive.
    AccentDim,
    Warn,
    Danger,
    /// Dark text on the theme colour: the active tab and pane.
    Selected,
}

/// The 16 colours of the Linux console, in the order of their numbers.
const CONSOLE_COLORS: [Rgb; 16] = [
    Rgb(0x00, 0x00, 0x00),
    Rgb(0xaa, 0x00, 0x00),
    Rgb(0x00, 0xaa, 0x00),
    Rgb(0xaa, 0x55, 0x00),
    Rgb(0x00, 0x00, 0xaa),
    Rgb(0xaa, 0x00, 0xaa),
    Rgb(0x00, 0xaa, 0xaa),
    Rgb(0xaa, 0xaa, 0xaa),
    Rgb(0x55, 0x55, 0x55),
    Rgb(0xff, 0x55, 0x55),
    Rgb(0x55, 0xff, 0x55),
    Rgb(0xff, 0xff, 0x55),
    Rgb(0x55, 0x55, 0xff),
    Rgb(0xff, 0x55, 0xff),
    Rgb(0x55, 0xff, 0xff),
    Rgb(0xff, 0xff, 0xff),
];

/// The colour of number `index` in the 256-colour table.
pub fn indexed_rgb(index: u8) -> Rgb {
    const STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match index {
        0..=15 => CONSOLE_COLORS[usize::from(index)],
        16..=231 => {
            let cube = usize::from(index - 16);
            Rgb(STEPS[cube / 36], STEPS[cube / 6 % 6], STEPS[cube % 6])
        }
        _ => {
            let grey = 8 + 10 * (index - 232);
            Rgb(grey, grey, grey)
        }
    }
}

fn nearest(color: Rgb, candidates: impl Iterator<Item = u8>) -> u8 {
    candidates
        .min_by_key(|index| indexed_rgb(*index).distance(color))
        .unwrap_or(0)
}

/// The nearest of the colours 16 to 255, without trying all of them: this
/// runs for every cell of every frame.
fn nearest_of_256(color: Rgb) -> u8 {
    // In the colour cube each channel can be chosen on its own.
    let step = |value: u8| match value {
        0..=47 => 0,
        48..=114 => 1,
        _ => (value - 35) / 40,
    };
    let cube = 16 + 36 * step(color.0) + 6 * step(color.1) + step(color.2);
    // Of the greys, only the two around the weighted average can be nearest.
    let average = (u32::from(color.0) * 3 + u32::from(color.1) * 4 + u32::from(color.2) * 2) / 9;
    let below = (average.saturating_sub(8) / 10).min(23) as u8;
    let above = (below + 1).min(23);
    nearest(color, [cube, 232 + below, 232 + above].into_iter())
}

/// A colour as a program in a pane asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellColor {
    /// The pane's own text or background colour.
    Default,
    /// One of the 256 numbered colours.
    Indexed(u8),
    Rgb(Rgb),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellAttributes {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
    pub inverse: bool,
}

/// Turns roles and cell colours into what the screen can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub theme: Theme,
    pub depth: ColorDepth,
}

impl Palette {
    pub fn new(theme: Theme, depth: ColorDepth) -> Self {
        Palette { theme, depth }
    }

    fn label(&self) -> Rgb {
        self.theme.text.mixed(self.theme.background, 0.6)
    }

    fn accent_dim(&self) -> Rgb {
        self.theme.accent.mixed(self.theme.background, 0.45)
    }

    /// An exact colour on a screen that has it, the nearest one otherwise.
    fn rgb(&self, color: Rgb) -> Color {
        match self.depth {
            ColorDepth::TrueColor => Color::Rgb(color.0, color.1, color.2),
            ColorDepth::Ansi256 => Color::Indexed(nearest_of_256(color)),
            ColorDepth::Ansi16 => Color::Indexed(nearest(color, 0..16)),
        }
    }

    /// The empty screen. The console keeps its own black, which no colour
    /// number can name.
    pub fn background(&self) -> Color {
        match self.depth {
            ColorDepth::Ansi16 => Color::Reset,
            _ => self.rgb(self.theme.background),
        }
    }

    pub fn style(&self, role: Role) -> Style {
        let base = Style::new().bg(self.background());
        if self.depth == ColorDepth::Ansi16 {
            // Chosen by hand: the nearest colour is not always the readable one.
            return match role {
                Role::Text => base.fg(Color::Indexed(7)),
                Role::Label => base.fg(Color::Indexed(6)),
                Role::Accent => base.fg(Color::Indexed(10)),
                Role::AccentDim => base.fg(Color::Indexed(2)),
                Role::Warn => base.fg(Color::Indexed(11)),
                Role::Danger => base.fg(Color::Indexed(9)),
                Role::Selected => Style::new().fg(Color::Indexed(0)).bg(Color::Indexed(2)),
            };
        }
        match role {
            Role::Text => base.fg(self.rgb(self.theme.text)),
            Role::Label => base.fg(self.rgb(self.label())),
            Role::Accent => base.fg(self.rgb(self.theme.accent)),
            Role::AccentDim => base.fg(self.rgb(self.accent_dim())),
            Role::Warn => base.fg(self.rgb(self.theme.warn)),
            Role::Danger => base.fg(self.rgb(self.theme.danger)),
            Role::Selected => Style::new()
                .fg(self.rgb(self.theme.background))
                .bg(self.rgb(self.theme.accent))
                .add_modifier(Modifier::BOLD),
        }
    }

    /// The style of one character of a program running in a pane.
    pub fn cell(&self, fg: CellColor, bg: CellColor, attributes: CellAttributes) -> Style {
        let (fg, bg) = if attributes.inverse {
            (self.resolved(bg, false), self.resolved(fg, true))
        } else {
            (self.resolved(fg, true), self.resolved(bg, false))
        };
        if self.depth == ColorDepth::Ansi16 {
            return self.console_cell(fg, bg, attributes);
        }

        let mut style = Style::new();
        let fg = match fg {
            Resolved::Rgb(color) if attributes.dim => Resolved::Rgb(color.mixed(bg.rgb(), 0.6)),
            Resolved::Indexed(index) if attributes.dim => {
                Resolved::Rgb(indexed_rgb(index).mixed(bg.rgb(), 0.6))
            }
            other => other,
        };
        style = style.fg(self.resolved_color(fg));
        style = style.bg(self.resolved_color(bg));
        let mut modifier = Modifier::empty();
        modifier.set(Modifier::BOLD, attributes.bold);
        modifier.set(Modifier::ITALIC, attributes.italic);
        modifier.set(Modifier::UNDERLINED, attributes.underline);
        modifier.set(Modifier::CROSSED_OUT, attributes.strikeout);
        style.add_modifier(modifier)
    }

    /// The console shows bold as a brighter colour and replaces the colour of
    /// underlined, italic and dim text with fixed ones. So the brightness is
    /// chosen here and no attribute is sent at all.
    fn console_cell(&self, fg: Resolved, bg: Resolved, attributes: CellAttributes) -> Style {
        let background = match bg {
            Resolved::Indexed(index @ 0..=15) => index % 8,
            other => nearest(other.rgb(), 0..8),
        };
        let mut text = match fg {
            Resolved::Indexed(index @ 0..=15) => index,
            other => nearest(other.rgb(), 0..16),
        };
        if attributes.bold && text < 8 {
            text += 8;
        }
        if attributes.dim && text >= 8 && !attributes.bold {
            text -= 8;
        }
        if text == background && fg.rgb() != bg.rgb() {
            // Two different colours fell on the same one: keep the text visible.
            text = if fg.rgb().brightness() > bg.rgb().brightness() {
                if background == 7 {
                    15
                } else {
                    7
                }
            } else if background == 0 {
                8
            } else {
                0
            };
        }
        let background = match bg {
            Resolved::Rgb(color) if color == self.theme.background => Color::Reset,
            _ => Color::Indexed(background),
        };
        Style::new().fg(Color::Indexed(text)).bg(background)
    }

    fn resolved(&self, color: CellColor, is_text: bool) -> Resolved {
        match color {
            CellColor::Default if is_text => Resolved::Rgb(self.theme.text),
            CellColor::Default => Resolved::Rgb(self.theme.background),
            CellColor::Indexed(index) => Resolved::Indexed(index),
            CellColor::Rgb(color) => Resolved::Rgb(color),
        }
    }

    fn resolved_color(&self, color: Resolved) -> Color {
        match color {
            // The numbered colours belong to the screen underneath, so a
            // console theme set there applies inside the panes too.
            Resolved::Indexed(index) => Color::Indexed(index),
            Resolved::Rgb(color) => self.rgb(color),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resolved {
    Indexed(u8),
    Rgb(Rgb),
}

impl Resolved {
    fn rgb(self) -> Rgb {
        match self {
            Resolved::Indexed(index) => indexed_rgb(index),
            Resolved::Rgb(color) => color,
        }
    }
}

/// The symbols the interface draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyphs {
    pub horizontal: &'static str,
    pub vertical: &'static str,
    pub bar_full: &'static str,
    pub bar_empty: &'static str,
    /// Fill of one cell of a graph, from empty to full.
    pub levels: &'static [&'static str],
    pub down: &'static str,
    pub up: &'static str,
    /// Marks text that was cut short.
    pub more: &'static str,
}

impl Glyphs {
    pub fn of(set: GlyphSet) -> &'static Glyphs {
        match set {
            GlyphSet::Plain => &PLAIN,
            GlyphSet::Rich => &RICH,
        }
    }
}

/// What the console fonts have in common, the Latin-2 ones included: those
/// make room for accented letters by dropping the half blocks.
const PLAIN: Glyphs = Glyphs {
    horizontal: "─",
    vertical: "│",
    bar_full: "█",
    bar_empty: "░",
    levels: &[" ", "▒", "█"],
    down: "↓",
    up: "↑",
    more: "~",
};

const RICH: Glyphs = Glyphs {
    horizontal: "─",
    vertical: "│",
    bar_full: "█",
    bar_empty: "░",
    levels: &[" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"],
    down: "↓",
    up: "↑",
    more: "…",
};

#[cfg(test)]
mod tests {
    use super::*;

    fn console() -> Palette {
        Palette::new(MOTHER, ColorDepth::Ansi16)
    }

    #[test]
    fn the_screen_is_recognised_from_its_terminal_type() {
        let detect = |term, colorterm| Capabilities::detect(term, colorterm);
        let plain = Capabilities {
            depth: ColorDepth::Ansi16,
            glyphs: GlyphSet::Plain,
        };
        assert_eq!(detect(Some("linux"), None), plain);
        assert_eq!(detect(Some("linux"), Some("truecolor")), plain);
        assert_eq!(detect(None, None), plain);
        assert_eq!(detect(Some("vt220"), None), plain);
        assert_eq!(
            detect(Some("xterm-256color"), None),
            Capabilities {
                depth: ColorDepth::Ansi256,
                glyphs: GlyphSet::Rich
            }
        );
        assert_eq!(
            detect(Some("xterm-256color"), Some("truecolor")).depth,
            ColorDepth::TrueColor
        );
        assert_eq!(detect(Some("xterm"), None).depth, ColorDepth::Ansi16);
    }

    #[test]
    fn the_theme_keeps_its_green_on_every_screen() {
        let accent = |depth| Palette::new(MOTHER, depth).style(Role::Accent).fg;
        assert_eq!(
            accent(ColorDepth::TrueColor),
            Some(Color::Rgb(0x00, 0xff, 0x41))
        );
        // 47 is #00ff5f, the nearest of the 256.
        assert_eq!(accent(ColorDepth::Ansi256), Some(Color::Indexed(47)));
        assert_eq!(accent(ColorDepth::Ansi16), Some(Color::Indexed(10)));
    }

    #[test]
    fn the_quick_search_finds_a_nearest_colour() {
        for red in (0..=255).step_by(5) {
            for green in (0..=255).step_by(3) {
                for blue in (0..=255).step_by(5) {
                    let color = Rgb(red, green, blue);
                    let quick = indexed_rgb(nearest_of_256(color)).distance(color);
                    let best = indexed_rgb(nearest(color, 16..=255)).distance(color);
                    assert_eq!(quick, best, "{color:?}");
                }
            }
        }
    }

    #[test]
    fn the_console_only_gets_colours_it_has() {
        let palette = console();
        let roles = [
            Role::Text,
            Role::Label,
            Role::Accent,
            Role::AccentDim,
            Role::Warn,
            Role::Danger,
            Role::Selected,
        ];
        for role in roles {
            let style = palette.style(role);
            assert!(
                matches!(style.fg, Some(Color::Indexed(0..=15))),
                "{role:?}: {style:?}"
            );
            assert!(
                matches!(style.bg, Some(Color::Reset | Color::Indexed(0..=7))),
                "{role:?}: {style:?}"
            );
            assert_eq!(style.add_modifier, Modifier::empty(), "{role:?}");
        }
    }

    #[test]
    fn console_cells_stay_readable() {
        let palette = console();
        let plain = CellAttributes::default();
        let bold = CellAttributes {
            bold: true,
            ..plain
        };

        // Bold is a brighter colour there, not an attribute.
        let style = palette.cell(CellColor::Indexed(2), CellColor::Default, bold);
        assert_eq!(style.fg, Some(Color::Indexed(10)));
        assert_eq!(style.bg, Some(Color::Reset));
        assert_eq!(style.add_modifier, Modifier::empty());

        // 24-bit colours fall on the nearest of the 16.
        let orange = CellColor::Rgb(Rgb(0xff, 0x55, 0x55));
        assert_eq!(
            palette.cell(orange, CellColor::Default, plain).fg,
            Some(Color::Indexed(9))
        );

        // A bright background does not exist: the dark one is used, and text
        // that would vanish on it is moved away.
        let style = palette.cell(CellColor::Indexed(2), CellColor::Indexed(10), plain);
        assert_eq!(style.bg, Some(Color::Indexed(2)));
        assert_ne!(style.fg, Some(Color::Indexed(2)));

        // Dark grey on black, as htop draws its meters, stays dark grey.
        let grey = palette.cell(CellColor::Indexed(8), CellColor::Indexed(0), plain);
        assert_eq!(
            (grey.fg, grey.bg),
            (Some(Color::Indexed(8)), Some(Color::Indexed(0)))
        );
    }

    #[test]
    fn inverse_text_swaps_the_colours_itself() {
        let inverse = CellAttributes {
            inverse: true,
            ..CellAttributes::default()
        };
        let style = Palette::new(MOTHER, ColorDepth::TrueColor).cell(
            CellColor::Default,
            CellColor::Default,
            inverse,
        );
        assert_eq!(style.fg, Some(Color::Rgb(0x05, 0x08, 0x0d)));
        assert_eq!(style.bg, Some(Color::Rgb(0xaa, 0xcf, 0xd1)));
        assert!(!style.add_modifier.contains(Modifier::REVERSED));

        let style = console().cell(CellColor::Default, CellColor::Default, inverse);
        assert_eq!(
            (style.fg, style.bg),
            (Some(Color::Indexed(0)), Some(Color::Indexed(7)))
        );
    }

    #[test]
    fn numbered_colours_follow_the_usual_table() {
        assert_eq!(indexed_rgb(196), Rgb(255, 0, 0));
        assert_eq!(indexed_rgb(232), Rgb(8, 8, 8));
        assert_eq!(indexed_rgb(255), Rgb(238, 238, 238));
    }
}
