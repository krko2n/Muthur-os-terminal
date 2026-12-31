//! The typefaces: which one the letters come from, how large a cell is with
//! it, and every symbol turned into ink so far.
//!
//! The grid is always as wide as the letters of the terminal's own typeface,
//! Share Tech Mono, so that a change of typeface changes the look and not the
//! number of columns. The desktop edition's display typefaces are not of a
//! fixed width; their letters are sized so that an `M` fills a cell, and each
//! letter stands in the middle of its own.

use fontdue::{Font, FontSettings};
use muthur_tui::graphics::Typeface;
use std::collections::HashMap;

/// The typeface of the desktop edition's terminal.
const SHARE_TECH_MONO: &[u8] = include_bytes!("../fonts/ShareTechMono-Regular.ttf");
/// The desktop edition's display typefaces (SIL Open Font License, see
/// public/fonts/CREDITS.md).
const ORBITRON: &[u8] = include_bytes!("../../../public/fonts/Orbitron-Regular.ttf");
const RAJDHANI: &[u8] = include_bytes!("../../../public/fonts/Rajdhani-Regular.ttf");
const AUDIOWIDE: &[u8] = include_bytes!("../../../public/fonts/Audiowide-Regular.ttf");

/// One symbol of a font, as ink.
pub struct Glyph {
    /// Where its top left corner is, from the top left of the cell.
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub coverage: Vec<u8>,
}

struct Face {
    font: Font,
    /// The size at which its letters fit the cell.
    size: f32,
    /// Every letter is as wide as the cell.
    fixed: bool,
}

/// The typefaces, and every symbol drawn from them so far.
pub struct Fonts {
    /// The first is the typeface of the interface; the others fill its gaps.
    faces: Vec<Face>,
    pub cell: (usize, usize),
    pub baseline: i32,
    /// The size of the letters in pixels.
    size: f32,
    glyphs: HashMap<char, Option<Glyph>>,
    /// Letters at other sizes, for the large clock: by letter and height.
    large: HashMap<(char, u32), Option<(Glyph, f32)>>,
}

fn load(bytes: &[u8]) -> Result<Font, String> {
    Font::from_bytes(bytes, FontSettings::default()).map_err(str::to_string)
}

/// The width of a letter for every pixel of size.
fn advance(font: &Font, letter: char) -> f32 {
    font.metrics(letter, 100.0).advance_width / 100.0
}

fn fixed(font: &Font) -> bool {
    (advance(font, 'i') - advance(font, 'M')).abs() < 0.01
}

impl Fonts {
    /// The cell is as wide as the terminal typeface's letters at about `size`
    /// pixels, to the nearest even number so that it covers whole pixels of
    /// the glow layer. `system` are font files of the system, for the
    /// symbols the built-in typefaces lack.
    pub fn new(size: f32, typeface: Typeface, system: &[Vec<u8>]) -> Result<Fonts, String> {
        let mono = load(SHARE_TECH_MONO)?;
        let width = ((size * advance(&mono, 'M') / 2.0).round() * 2.0).max(4.0);
        Fonts::of_width(width as usize, typeface, system)
    }

    /// The same for a cell exactly `width` pixels wide.
    pub fn of_width(width: usize, typeface: Typeface, system: &[Vec<u8>]) -> Result<Fonts, String> {
        let mono = load(SHARE_TECH_MONO)?;
        let width = (width as f32).max(4.0);
        let size = width / advance(&mono, 'M');
        let line = mono
            .horizontal_line_metrics(size)
            .ok_or("the typeface has no line height")?;
        let letters = line.ascent - line.descent;
        let height = ((letters + line.line_gap) / 2.0).ceil() * 2.0;
        let baseline = (line.ascent + (height - letters) / 2.0).round() as i32;

        let chosen = match typeface {
            Typeface::ShareTech => None,
            Typeface::Orbitron => Some(ORBITRON),
            Typeface::Rajdhani => Some(RAJDHANI),
            Typeface::Audiowide => Some(AUDIOWIDE),
            // The first fixed-width typeface of the system.
            Typeface::Bios => system
                .iter()
                .map(Vec::as_slice)
                .find(|bytes| load(bytes).is_ok_and(|font| fixed(&font))),
        };
        let mut faces = Vec::new();
        let mut add = |font: Font| {
            let wide = advance(&font, 'M');
            if wide > 0.0 {
                let fixed = fixed(&font);
                // Never taller than the terminal typeface: a narrow typeface
                // would otherwise outgrow the line.
                let size = (width / wide).min(size * 1.15);
                faces.push(Face { font, size, fixed });
            }
        };
        if let Some(font) = chosen.and_then(|bytes| load(bytes).ok()) {
            add(font);
        }
        add(mono);
        for bytes in system {
            // A font that cannot be read is left out; the others still work.
            if let Ok(font) = load(bytes) {
                add(font);
            }
        }
        Ok(Fonts {
            faces,
            cell: (width as usize, height as usize),
            baseline,
            size,
            glyphs: HashMap::new(),
            large: HashMap::new(),
        })
    }

    /// The symbol from the first face that has it.
    pub fn glyph(&mut self, symbol: char) -> Option<&Glyph> {
        let (faces, baseline, cell) = (&self.faces, self.baseline, self.cell.0 as f32);
        self.glyphs
            .entry(symbol)
            .or_insert_with(|| {
                let face = faces.iter().find(|face| face.font.has_glyph(symbol))?;
                let (metrics, coverage) = face.font.rasterize(symbol, face.size);
                // Letters of uneven width stand in the middle of their cell.
                // Marks that join the letter before them stay where they are.
                let centred = if face.fixed || metrics.advance_width <= 0.0 {
                    0
                } else {
                    ((cell - metrics.advance_width) / 2.0).round() as i32
                };
                Some(Glyph {
                    left: metrics.xmin + centred,
                    top: baseline - metrics.ymin - metrics.height as i32,
                    width: metrics.width,
                    coverage,
                })
            })
            .as_ref()
    }

    /// A letter of the interface's typeface `height` pixels high, for large
    /// text, with the distance to the next letter. Its `top` is measured from
    /// the top of a line of that height.
    pub fn large(&mut self, symbol: char, height: u32) -> Option<&(Glyph, f32)> {
        let faces = &self.faces;
        self.large
            .entry((symbol, height))
            .or_insert_with(|| {
                let face = faces.iter().find(|face| face.font.has_glyph(symbol))?;
                // Capitals and digits are about seven tenths of the size.
                let size = height as f32 / 0.7;
                let (metrics, coverage) = face.font.rasterize(symbol, size);
                let glyph = Glyph {
                    left: metrics.xmin,
                    top: height as i32 - metrics.ymin - metrics.height as i32,
                    width: metrics.width,
                    coverage,
                };
                Some((glyph, metrics.advance_width))
            })
            .as_ref()
    }

    /// The height of a capital letter of the ordinary size, as [`large`]
    /// counts heights.
    ///
    /// [`large`]: Fonts::large
    pub fn letter(&self) -> u32 {
        (self.size * 0.7).round().max(4.0) as u32
    }

    /// Whether any typeface has the symbol.
    pub fn has(&self, symbol: char) -> bool {
        self.faces.iter().any(|face| face.font.has_glyph(symbol))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(glyph: &Glyph) -> usize {
        glyph
            .coverage
            .iter()
            .filter(|amount| **amount > 127)
            .count()
    }

    #[test]
    fn the_grid_is_the_same_with_every_typeface() {
        let cells: Vec<(usize, usize)> = Typeface::ALL
            .iter()
            .map(|face| Fonts::new(16.0, *face, &[]).expect("built in").cell)
            .collect();
        assert!(cells.iter().all(|cell| *cell == cells[0]), "{cells:?}");
        let (width, height) = cells[0];
        assert_eq!((width % 2, height % 2), (0, 0), "cells have even sides");
    }

    #[test]
    fn each_typeface_draws_its_own_letters() {
        let shape = |face| {
            let mut fonts = Fonts::new(20.0, face, &[]).expect("built in");
            let glyph = fonts.glyph('R').expect("every typeface has an R");
            (glyph.width, glyph.coverage.clone())
        };
        let plain = shape(Typeface::ShareTech);
        for face in [Typeface::Orbitron, Typeface::Rajdhani, Typeface::Audiowide] {
            assert_ne!(shape(face), plain, "{face:?}");
        }
        // Without a font of the system the setup-screen look is the
        // terminal typeface.
        assert_eq!(shape(Typeface::Bios), plain);
    }

    #[test]
    fn letters_of_uneven_width_stay_in_their_cell() {
        for face in [Typeface::Orbitron, Typeface::Rajdhani, Typeface::Audiowide] {
            let mut fonts = Fonts::new(18.0, face, &[]).expect("built in");
            let cell = fonts.cell.0 as i32;
            for letter in ['M', 'A', 'i', 'l', '0', '8'] {
                let glyph = fonts.glyph(letter).expect("a common letter");
                let right = glyph.left + glyph.width as i32;
                assert!(glyph.left >= -1 && right <= cell + 1, "{face:?} {letter}");
            }
            // A narrow letter stands in the middle, not at the left.
            let narrow = fonts.glyph('i').expect("an i");
            let middle = narrow.left * 2 + narrow.width as i32;
            assert!((middle - cell).abs() <= 3, "{face:?}: {middle} of {cell}");
        }
    }

    #[test]
    fn symbols_the_typeface_lacks_come_from_the_next_one() {
        let mut fonts = Fonts::new(16.0, Typeface::Orbitron, &[]).expect("built in");
        // Orbitron has no arrow; the terminal typeface has no Chinese.
        assert!(fonts.has('A') && fonts.glyph('A').is_some());
        assert!(!fonts.has('中') && fonts.glyph('中').is_none());
    }

    #[test]
    fn large_letters_are_as_high_as_asked() {
        let mut fonts = Fonts::new(16.0, Typeface::ShareTech, &[]).expect("built in");
        let (glyph, advance) = fonts.large('8', 40).expect("a digit");
        let rows = glyph.coverage.len() / glyph.width.max(1);
        assert!((36..=44).contains(&rows), "{rows} rows for 40 pixels");
        assert!(
            (0..=3).contains(&glyph.top),
            "it starts at the top: {}",
            glyph.top
        );
        assert!(*advance > glyph.width as f32);
        let small = ink(&fonts.large('8', 20).expect("a digit").0);
        let large = ink(&fonts.large('8', 40).expect("a digit").0);
        assert!(large > small * 3, "{small} {large}");
    }
}
