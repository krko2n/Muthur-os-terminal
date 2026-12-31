//! From cells to pixels. The interface draws into a grid of cells, as it does
//! for a terminal; this turns every cell into pixels with a real typeface and
//! adds what a terminal cannot do: the glow around everything that is lit.
//!
//! Nothing here knows about a screen. The picture is kept in memory and
//! [`Raster::compose`] writes the part that changed into any buffer of
//! 32-bit pixels, which is what makes it testable without a graphics card.

use crate::shapes::{self, Coverage};
use fontdue::{Font, FontSettings};
use std::collections::HashMap;

/// The typeface of the desktop edition's terminal.
const SHARE_TECH_MONO: &[u8] = include_bytes!("../fonts/ShareTechMono-Regular.ttf");

/// Red, green, blue.
pub type Rgb = [u8; 3];

/// A rectangle of pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Area {
    pub fn right(self) -> usize {
        self.x + self.width
    }

    pub fn bottom(self) -> usize {
        self.y + self.height
    }

    pub fn contains(self, x: usize, y: usize) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    /// The smallest rectangle around both.
    pub fn joined(self, other: Area) -> Area {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Area {
            x,
            y,
            width: self.right().max(other.right()) - x,
            height: self.bottom().max(other.bottom()) - y,
        }
    }

    /// Wider by `by` pixels on every side, cut to a screen of `within`, with
    /// even edges so that it covers whole pixels of the half-size glow layer.
    fn grown(self, by: usize, within: (usize, usize)) -> Area {
        let x = self.x.saturating_sub(by) & !1;
        let y = self.y.saturating_sub(by) & !1;
        let right = (self.right() + by).next_multiple_of(2).min(within.0);
        let bottom = (self.bottom() + by).next_multiple_of(2).min(within.1);
        Area {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

/// How a cell's symbol is drawn besides its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ink {
    pub bold: bool,
    pub underline: bool,
    pub crossed: bool,
}

/// The glow around lit pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// How far the light spreads: pixels of the half-size glow layer that
    /// each of the two blur passes reaches to either side.
    pub radius: usize,
    /// How bright the glow is; 1.0 adds the blurred light as it is.
    pub strength: f32,
}

impl Glow {
    pub const DEFAULT: Glow = Glow {
        radius: 3,
        strength: 1.2,
    };

    /// How many screen pixels away from a lit pixel the glow can show.
    pub fn reach(self) -> usize {
        // Two passes of `radius` in the half-size layer, and one more of its
        // pixels, which is two on the screen, for where the layers meet.
        self.radius * 4 + 2
    }
}

/// One symbol of a font, as ink.
struct Glyph {
    /// Where its top left corner is, from the top left of the cell.
    left: i32,
    top: i32,
    width: usize,
    coverage: Vec<u8>,
}

/// The typefaces, and every symbol drawn from them so far.
struct Fonts {
    /// Each face with the size at which its letters are one cell wide. The
    /// first is the typeface of the interface; the others fill its gaps.
    faces: Vec<(Font, f32)>,
    cell: (usize, usize),
    baseline: i32,
    glyphs: HashMap<char, Option<Glyph>>,
}

impl Fonts {
    /// The cell is as wide as the letters at about `size` pixels, to the
    /// nearest even number so that it covers whole pixels of the glow layer.
    fn new(size: f32, more: &[Vec<u8>]) -> Result<Fonts, String> {
        let load = |bytes: &[u8]| Font::from_bytes(bytes, FontSettings::default());
        let main = load(SHARE_TECH_MONO)?;
        // The width of a letter for every pixel of size.
        let advance = |font: &Font| font.metrics('M', 100.0).advance_width / 100.0;
        let width = ((size * advance(&main) / 2.0).round() * 2.0).max(4.0);
        let size = width / advance(&main);
        let line = main
            .horizontal_line_metrics(size)
            .ok_or("the typeface has no line height")?;
        let letters = line.ascent - line.descent;
        let height = ((letters + line.line_gap) / 2.0).ceil() * 2.0;
        let baseline = (line.ascent + (height - letters) / 2.0).round() as i32;

        let mut faces = vec![(main, size)];
        for bytes in more {
            // A font that cannot be read is left out; the others still work.
            if let Ok(font) = load(bytes) {
                let wide = advance(&font);
                if wide > 0.0 {
                    faces.push((font, width / wide));
                }
            }
        }
        Ok(Fonts {
            faces,
            cell: (width as usize, height as usize),
            baseline,
            glyphs: HashMap::new(),
        })
    }

    /// The symbol from the first face that has it.
    fn glyph(&mut self, symbol: char) -> Option<&Glyph> {
        let (faces, baseline) = (&self.faces, self.baseline);
        self.glyphs
            .entry(symbol)
            .or_insert_with(|| {
                let (font, size) = faces.iter().find(|(font, _)| font.has_glyph(symbol))?;
                let (metrics, coverage) = font.rasterize(symbol, *size);
                Some(Glyph {
                    left: metrics.xmin,
                    top: baseline - metrics.ymin - metrics.height as i32,
                    width: metrics.width,
                    coverage,
                })
            })
            .as_ref()
    }
}

/// The picture of the interface, and what of it has changed.
pub struct Raster {
    /// The screen in pixels.
    size: (usize, usize),
    columns: u16,
    rows: u16,
    /// Where the grid starts: what is left over is shared by both sides.
    origin: (usize, usize),
    fonts: Fonts,
    /// The sharp picture, one `0x00RRGGBB` per pixel.
    picture: Vec<u32>,
    /// Only what is lit, at half the size: the glow is blurred from this.
    light: Vec<Rgb>,
    /// The text colour of every cell, for the cursor.
    text: Vec<Rgb>,
    ink: Coverage,
    glow: Option<Glow>,
    /// What changed since the last [`compose`](Self::compose), as rectangles.
    changed: Vec<Area>,
    cursor: Option<(u16, u16)>,
    cursor_drawn: Option<(u16, u16)>,
}

/// The size of letters, in pixels, for a screen `height` pixels high that says
/// it is `millimetres` high.
///
/// Letters of 16 pixels suit an ordinary monitor, which has about 96 dots to
/// the inch. Where the dots are finer the letters get more of them, so that
/// they stay as large to the eye: a laptop with a sharp screen would
/// otherwise show letters too small to read. They never get so large that
/// fewer than 36 lines fit.
///
/// A screen that tells no size, or one that cannot be true (televisions and
/// projectors often give their shape instead, such as 160 by 90), gets 16
/// pixels, or more when it has room for more than 56 lines of them.
pub fn letter_size(height: usize, millimetres: Option<u32>) -> f32 {
    const ORDINARY: f32 = 16.0;
    const DOTS_PER_INCH: f32 = 96.0;
    /// A cell is this much higher than the letters' size.
    const LINE: f32 = 1.125;
    let height = height as f32;
    let wanted = match millimetres.filter(|size| *size >= 100) {
        Some(size) => ORDINARY * (height * 25.4 / size as f32) / DOTS_PER_INCH,
        None => height / (56.0 * LINE),
    };
    let most = height / (36.0 * LINE);
    wanted.max(ORDINARY).min(most).floor().clamp(10.0, 64.0)
}

impl Raster {
    /// A picture for a screen of `width` by `height` pixels with letters of
    /// about `font_size` pixels. `more_fonts` are font files for the symbols
    /// the built-in typeface lacks.
    pub fn new(
        width: usize,
        height: usize,
        font_size: f32,
        more_fonts: &[Vec<u8>],
        glow: Option<Glow>,
    ) -> Result<Raster, String> {
        let fonts = Fonts::new(font_size, more_fonts)?;
        let (cell_width, cell_height) = fonts.cell;
        let columns = (width / cell_width).min(usize::from(u16::MAX));
        let rows = (height / cell_height).min(usize::from(u16::MAX));
        if columns == 0 || rows == 0 {
            return Err(format!(
                "a screen of {width}x{height} has no room for letters of {cell_width}x{cell_height}"
            ));
        }
        let origin = (
            ((width - columns * cell_width) / 2) & !1,
            ((height - rows * cell_height) / 2) & !1,
        );
        Ok(Raster {
            size: (width, height),
            columns: columns as u16,
            rows: rows as u16,
            origin,
            fonts,
            picture: vec![0; width * height],
            light: vec![[0; 3]; width.div_ceil(2) * height.div_ceil(2)],
            text: vec![[0; 3]; columns * rows],
            ink: Coverage::default(),
            glow,
            changed: vec![Area {
                x: 0,
                y: 0,
                width,
                height,
            }],
            cursor: None,
            cursor_drawn: None,
        })
    }

    /// How many cells fit: columns and rows.
    pub fn grid(&self) -> (u16, u16) {
        (self.columns, self.rows)
    }

    /// The size of one cell in pixels.
    pub fn cell(&self) -> (usize, usize) {
        self.fonts.cell
    }

    /// The screen in pixels.
    pub fn size(&self) -> (usize, usize) {
        self.size
    }

    /// The pixels of the cell in column `x` and row `y`, `span` cells wide.
    pub fn cell_area(&self, x: u16, y: u16, span: usize) -> Area {
        let (width, height) = self.fonts.cell;
        Area {
            x: self.origin.0 + usize::from(x) * width,
            y: self.origin.1 + usize::from(y) * height,
            width: width * span,
            height,
        }
    }

    fn mark(&mut self, area: Area) {
        // Cells arrive row by row: neighbours on a row become one rectangle.
        if let Some(last) = self.changed.last_mut() {
            if last.y == area.y && last.height == area.height && last.right() == area.x {
                last.width += area.width;
                return;
            }
        }
        self.changed.push(area);
    }

    /// The rectangles to write for what changed: each with the reach of its
    /// light around it. A clock that ticks in one corner while a reading
    /// changes in another is two small parts, not the screen between them.
    fn parts(&mut self) -> Vec<Area> {
        let changed = std::mem::take(&mut self.changed);
        let size = self.size;
        let reach = self.glow.map(Glow::reach);
        let lit = |area: Area| reach.map_or(area, |reach| area.grown(reach, size));
        let Some(around) = changed.iter().copied().reduce(Area::joined) else {
            return Vec::new();
        };
        // Too many to sort out: one rectangle around them all.
        if changed.len() > 256 {
            return vec![lit(around)];
        }
        // Rows that lie exactly under each other are one block.
        let mut blocks: Vec<Area> = Vec::new();
        for area in changed {
            let above = blocks.iter_mut().find(|block| {
                block.x == area.x && block.width == area.width && block.bottom() == area.y
            });
            match above {
                Some(block) => block.height += area.height,
                None => blocks.push(area),
            }
        }
        let parts: Vec<Area> = blocks.into_iter().map(lit).collect();
        let around = lit(around);
        let pixels: usize = parts.iter().map(|part| part.width * part.height).sum();
        // Parts that fill most of the rectangle around them overlap or
        // nearly touch: writing that rectangle once is less work.
        if pixels * 10 > around.width * around.height * 7 {
            vec![around]
        } else {
            parts
        }
    }

    /// Where the cursor is shown; `None` hides it.
    pub fn set_cursor(&mut self, cursor: Option<(u16, u16)>) {
        self.cursor = cursor.filter(|(x, y)| *x < self.columns && *y < self.rows);
    }

    /// Everything is sent to the screen again with the next
    /// [`compose`](Self::compose): for a screen that lost its picture.
    pub fn redraw_all(&mut self) {
        let (width, height) = self.size;
        self.mark(Area {
            x: 0,
            y: 0,
            width,
            height,
        });
    }

    /// Paints one cell: its background, and `symbol` on it in `fg`.
    pub fn draw_cell(&mut self, x: u16, y: u16, symbol: &str, fg: Rgb, bg: Rgb, ink: Ink) {
        if x >= self.columns || y >= self.rows {
            return;
        }
        // One symbol per cell; marks that combine with it are left out.
        let character = symbol.chars().next().unwrap_or(' ');
        let wide = unicode_width::UnicodeWidthStr::width(symbol) > 1 && x + 1 < self.columns;
        let area = self.cell_area(x, y, if wide { 2 } else { 1 });
        let (width, height) = (area.width, area.height);
        let cell_width = self.fonts.cell.0 as i32;

        self.ink.reset(width, height);
        if character == ' ' {
            // Nothing to draw.
        } else if !shapes::draw(character, &mut self.ink) {
            match self.fonts.glyph(character) {
                Some(glyph) => {
                    for (at, amount) in glyph.coverage.iter().enumerate() {
                        let column = glyph.left + (at % glyph.width.max(1)) as i32;
                        let row = glyph.top + (at / glyph.width.max(1)) as i32;
                        self.ink.put(column, row, *amount);
                        if ink.bold {
                            // The typeface has one weight: bold is the same
                            // letter again, one pixel to the right.
                            self.ink.put(column + 1, row, *amount);
                        }
                    }
                }
                // No typeface has it: a hollow box, as tall as a capital.
                None => {
                    let (top, bottom) = (self.fonts.baseline * 3 / 10, self.fonts.baseline);
                    let (left, right) = (1, width as i32 - 1);
                    self.ink.fill(left, top, right, top + 1, 255);
                    self.ink.fill(left, bottom - 1, right, bottom, 255);
                    self.ink.fill(left, top, left + 1, bottom, 255);
                    self.ink.fill(right - 1, top, right, bottom, 255);
                }
            }
        }
        let line = (cell_width / 8).max(1);
        if ink.underline {
            let top = (self.fonts.baseline + 1).min(height as i32 - line);
            self.ink.fill(0, top, width as i32, top + line, 255);
        }
        if ink.crossed {
            let top = self.fonts.baseline * 2 / 3;
            self.ink.fill(0, top, width as i32, top + line, 255);
        }

        // Most of a screen is empty cells and most of a letter's cell is
        // background: only the soft edges of the ink need mixing.
        let blank = character == ' ' && !ink.underline && !ink.crossed;
        let packed = |[red, green, blue]: Rgb| {
            u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue)
        };
        let mix = |from: u8, to: u8, amount: u32| {
            ((u32::from(from) * (255 - amount) + u32::from(to) * amount + 127) / 255) as u8
        };
        let (paper, full) = (packed(bg), packed(fg));
        for row in 0..height {
            let start = (area.y + row) * self.size.0 + area.x;
            let line = &mut self.picture[start..start + width];
            if blank {
                line.fill(paper);
                continue;
            }
            for (column, pixel) in line.iter_mut().enumerate() {
                *pixel = match u32::from(self.ink.at(column, row)) {
                    0 => paper,
                    255 => full,
                    amount => packed([0, 1, 2].map(|part| mix(bg[part], fg[part], amount))),
                };
            }
        }
        // The same ink at half the size, in the colour it shines in.
        let half_width = self.size.0.div_ceil(2);
        for row in 0..height / 2 {
            let start = (area.y / 2 + row) * half_width + area.x / 2;
            let line = &mut self.light[start..start + width / 2];
            if blank {
                line.fill([0; 3]);
                continue;
            }
            for (column, light) in line.iter_mut().enumerate() {
                let amount: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .map(|(right, down)| u32::from(self.ink.at(column * 2 + right, row * 2 + down)))
                    .sum();
                *light = match amount {
                    0 => [0; 3],
                    amount => fg.map(|part| (u32::from(part) * amount / (4 * 255)) as u8),
                };
            }
        }
        for column in 0..if wide { 2 } else { 1 } {
            let at = usize::from(y) * usize::from(self.columns) + usize::from(x + column);
            self.text[at] = fg;
        }
        self.mark(area);
    }

    /// The glow over `area`: what is lit around it, blurred. One colour for
    /// every pixel of the half-size layer that `area` covers, row by row.
    fn blurred(&self, area: Area, glow: Glow) -> Vec<Rgb> {
        let (half_width, half_height) = (self.size.0.div_ceil(2), self.size.1.div_ceil(2));
        let (left, top) = (area.x / 2, area.y / 2);
        let (width, height) = (area.width.div_ceil(2), area.height.div_ceil(2));
        // Each pass spoils `radius` pixels at the edges; the margin keeps the
        // part that is used exact.
        let margin = glow.radius * 2;
        let (wide, tall) = (width + margin * 2, height + margin * 2);
        let mut from = vec![[0u8; 3]; wide * tall];
        let mut to = from.clone();
        for row in 0..tall {
            let Some(y) = (top + row).checked_sub(margin).filter(|y| *y < half_height) else {
                continue;
            };
            for column in 0..wide {
                let x = (left + column).checked_sub(margin);
                if let Some(x) = x.filter(|x| *x < half_width) {
                    from[row * wide + column] = self.light[y * half_width + x];
                }
            }
        }
        for _ in 0..2 {
            average_rows(&from, &mut to, wide, glow.radius);
            average_columns(&to, &mut from, wide, glow.radius);
        }
        // As bright as the glow is set, once for each pixel of the layer.
        let strength = (glow.strength * 256.0) as u32;
        (0..height)
            .flat_map(|row| {
                let start = (row + margin) * wide + margin;
                from[start..start + width].iter()
            })
            .map(|light| light.map(|part| ((u32::from(part) * strength) >> 8).min(255) as u8))
            .collect()
    }

    /// Writes what has changed since the last call into `screen`: rows of
    /// `pitch` bytes, four bytes a pixel as blue, green, red and one unused.
    /// Returns the rectangles that were written; none if nothing changed.
    pub fn compose(&mut self, screen: &mut [u8], pitch: usize) -> Vec<Area> {
        if self.cursor != self.cursor_drawn {
            for (x, y) in [self.cursor, self.cursor_drawn].into_iter().flatten() {
                self.mark(self.cell_area(x, y, 1));
            }
            self.cursor_drawn = self.cursor;
        }
        let parts = self.parts();
        for part in &parts {
            self.write(*part, screen, pitch);
        }
        parts
    }

    /// Writes the pixels of `area`: the sharp picture, the glow of what is
    /// lit in and around it, and the cursor.
    fn write(&self, area: Area, screen: &mut [u8], pitch: usize) {
        let (width, _) = self.size;
        let glow = self
            .glow
            .map(|glow| (self.blurred(area, glow), area.width.div_ceil(2)));
        for y in area.y..area.bottom() {
            let row = &mut screen[y * pitch + area.x * 4..y * pitch + area.right() * 4];
            let sharp = &self.picture[y * width + area.x..y * width + area.right()];
            let light = glow.as_ref().map(|(light, light_width)| {
                let start = (y - area.y) / 2 * light_width;
                &light[start..start + light_width]
            });
            for (at, (pixel, sharp)) in row.as_chunks_mut::<4>().0.iter_mut().zip(sharp).enumerate()
            {
                let mut color = [(sharp >> 16) as u8, (sharp >> 8) as u8, *sharp as u8];
                // Most of the screen is in the dark: only where light falls
                // is there anything to add.
                if let Some(shine) = light
                    .map(|light| light[at / 2])
                    .filter(|shine| *shine != [0; 3])
                {
                    for (part, shine) in color.iter_mut().zip(shine) {
                        // Light adds up the way it does on a screen: what
                        // is bright already gains little, so lit shapes
                        // keep their colour and the glow shows around them.
                        let dark = 255 - u32::from(*part);
                        *part += (dark * u32::from(shine) / 255) as u8;
                    }
                }
                *pixel = [color[2], color[1], color[0], 0];
            }
        }
        // The cursor is a block in the colour of the text there, laid over
        // what was just written.
        let Some((x, y)) = self.cursor else {
            return;
        };
        let text = self.text[usize::from(y) * usize::from(self.columns) + usize::from(x)];
        let cell = self.cell_area(x, y, 1);
        for y in cell.y.max(area.y)..cell.bottom().min(area.bottom()) {
            for x in cell.x.max(area.x)..cell.right().min(area.right()) {
                let pixel = &mut screen[y * pitch + x * 4..y * pitch + x * 4 + 3];
                // Blue, green, red: the other way round from the colour.
                for (part, text) in pixel.iter_mut().zip(text.iter().rev()) {
                    *part = ((u32::from(*part) + u32::from(*text) * 3) / 4) as u8;
                }
            }
        }
    }
}

/// Dividing by the size of the blur's window, as a multiplication: a
/// division for every colour of every pixel is most of the work otherwise.
/// `(sum * share) >> 16` is exact for sums of bytes over any window used here.
fn share(radius: usize) -> u32 {
    (1 << 16) / (radius as u32 * 2 + 1) + 1
}

fn add(sum: &mut [u32; 3], pixel: Rgb) {
    for (part, value) in sum.iter_mut().zip(pixel) {
        *part += u32::from(value);
    }
}

fn subtract(sum: &mut [u32; 3], pixel: Rgb) {
    for (part, value) in sum.iter_mut().zip(pixel) {
        *part -= u32::from(value);
    }
}

/// Every pixel becomes the average of itself and `radius` pixels to its left
/// and right; beyond the ends of a row there is darkness. Rows are `width`
/// pixels.
fn average_rows(from: &[Rgb], to: &mut [Rgb], width: usize, radius: usize) {
    let share = share(radius);
    for (from, to) in from.chunks_exact(width).zip(to.chunks_exact_mut(width)) {
        let mut sum = [0u32; 3];
        for pixel in &from[..(radius + 1).min(width)] {
            add(&mut sum, *pixel);
        }
        for (at, pixel) in to.iter_mut().enumerate() {
            *pixel = sum.map(|part| ((part * share) >> 16) as u8);
            if let Some(entering) = from.get(at + radius + 1) {
                add(&mut sum, *entering);
            }
            if at >= radius {
                subtract(&mut sum, from[at - radius]);
            }
        }
    }
}

/// The same along the columns: `radius` pixels above and below. All columns
/// are done together, a row at a time, which is how the memory is laid out.
fn average_columns(from: &[Rgb], to: &mut [Rgb], width: usize, radius: usize) {
    let share = share(radius);
    let height = from.len() / width;
    let row = |at: usize| &from[at * width..(at + 1) * width];
    let mut sums = vec![[0u32; 3]; width];
    for at in 0..(radius + 1).min(height) {
        for (sum, pixel) in sums.iter_mut().zip(row(at)) {
            add(sum, *pixel);
        }
    }
    for (at, to) in to.chunks_exact_mut(width).enumerate() {
        for (pixel, sum) in to.iter_mut().zip(&sums) {
            *pixel = sum.map(|part| ((part * share) >> 16) as u8);
        }
        if at + radius + 1 < height {
            for (sum, pixel) in sums.iter_mut().zip(row(at + radius + 1)) {
                add(sum, *pixel);
            }
        }
        if at >= radius {
            for (sum, pixel) in sums.iter_mut().zip(row(at - radius)) {
                subtract(sum, *pixel);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_keep_their_size_to_the_eye() {
        // An ordinary monitor: 24 inches, 1920x1080, 296 mm high.
        assert_eq!(letter_size(1080, Some(296)), 16.0);
        // The same picture on a 14 inch laptop is much finer.
        assert_eq!(letter_size(1080, Some(173)), 26.0);
        // A large, coarse screen is looked at from further away.
        assert_eq!(letter_size(1080, Some(700)), 16.0);
        // Very fine screens stop where 36 lines still fit.
        assert_eq!(letter_size(2160, Some(165)), 53.0);
        // No size, or the shape instead of a size: go by the room there is.
        assert_eq!(letter_size(900, None), 16.0);
        assert_eq!(letter_size(1080, Some(90)), 17.0);
        assert_eq!(letter_size(2160, None), 34.0);
        // A small picture gets small letters rather than too few lines.
        assert_eq!(letter_size(480, None), 11.0);
        assert_eq!(letter_size(200, None), 10.0);
    }

    #[test]
    fn the_blur_averages_exactly_along_rows_and_columns() {
        // Against the plain sum and division.
        let line: Vec<Rgb> = (0..40u32)
            .map(|at| [(at * 37 % 256) as u8, 255, (at * at % 256) as u8])
            .collect();
        let expected = |radius: usize, at: usize| {
            let window = at.saturating_sub(radius)..(at + radius + 1).min(line.len());
            [0, 1, 2].map(|part| {
                let sum: usize = line[window.clone()]
                    .iter()
                    .map(|pixel| usize::from(pixel[part]))
                    .sum();
                (sum / (radius * 2 + 1)) as u8
            })
        };
        for radius in 0..=12usize {
            // The line as one row, and as one column.
            for width in [line.len(), 1] {
                let mut averaged = vec![[0; 3]; line.len()];
                if width == 1 {
                    average_columns(&line, &mut averaged, width, radius);
                } else {
                    average_rows(&line, &mut averaged, width, radius);
                }
                for (at, pixel) in averaged.iter().enumerate() {
                    assert_eq!(*pixel, expected(radius, at), "radius {radius}, pixel {at}");
                }
            }
        }
        // Rows and columns do not leak into each other: 4 rows of 10.
        let mut rows = vec![[0; 3]; line.len()];
        average_rows(&line, &mut rows, 10, 1);
        let sum = |pixels: [usize; 2]| pixels.map(|at| u32::from(line[at][0])).iter().sum::<u32>();
        assert_eq!(
            u32::from(rows[10][0]),
            sum([10, 11]) / 3,
            "a row starts anew"
        );
        let mut columns = vec![[0; 3]; line.len()];
        average_columns(&line, &mut columns, 10, 1);
        assert_eq!(
            u32::from(columns[35][0]),
            sum([25, 35]) / 3,
            "a column ends"
        );
    }

    const RED: Rgb = [255, 0, 0];
    const WHITE: Rgb = [255, 255, 255];
    const BLACK: Rgb = [0, 0, 0];
    const BLUE: Rgb = [0, 0, 200];

    /// A screen in memory, as the graphics card would hold it.
    struct Screen {
        width: usize,
        pixels: Vec<u8>,
    }

    impl Screen {
        fn new(raster: &Raster) -> Screen {
            let (width, height) = raster.size();
            // Rows are longer than their pixels, as on real cards.
            Screen {
                width,
                pixels: vec![0x77; (width * 4 + 12) * height],
            }
        }

        /// Shows what changed; the rectangle around all that was written.
        fn show(&mut self, raster: &mut Raster) -> Option<Area> {
            self.parts(raster).into_iter().reduce(Area::joined)
        }

        fn parts(&mut self, raster: &mut Raster) -> Vec<Area> {
            raster.compose(&mut self.pixels, self.width * 4 + 12)
        }

        fn at(&self, x: usize, y: usize) -> Rgb {
            let at = y * (self.width * 4 + 12) + x * 4;
            [self.pixels[at + 2], self.pixels[at + 1], self.pixels[at]]
        }

        /// How many pixels of `area` are not `color`.
        fn others(&self, area: Area, color: Rgb) -> usize {
            (area.y..area.bottom())
                .flat_map(|y| (area.x..area.right()).map(move |x| (x, y)))
                .filter(|(x, y)| self.at(*x, *y) != color)
                .count()
        }
    }

    fn raster(glow: Option<Glow>) -> Raster {
        Raster::new(200, 120, 16.0, &[], glow).expect("the built-in typeface loads")
    }

    #[test]
    fn the_grid_is_as_many_cells_as_fit_the_screen() {
        let raster = raster(None);
        let (width, height) = raster.cell();
        assert_eq!((width % 2, height % 2), (0, 0), "cells have even sides");
        assert!((7..=10).contains(&width) && (16..=22).contains(&height));
        assert_eq!(raster.grid(), ((200 / width) as u16, (120 / height) as u16));
        // What is left over is shared by both sides.
        let first = raster.cell_area(0, 0, 1);
        assert_eq!(first.x, ((200 % width) / 2) & !1);
        assert!(Raster::new(4, 4, 16.0, &[], None).is_err(), "no room");
    }

    #[test]
    fn a_cell_is_painted_in_its_colours_and_nothing_else_is() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        screen.show(&mut raster);
        let cell = raster.cell_area(3, 2, 1);
        raster.draw_cell(3, 2, "█", RED, BLUE, Ink::default());
        let written = screen.show(&mut raster);
        assert_eq!(written, Some(cell), "only the cell is sent to the screen");
        assert_eq!(screen.others(cell, RED), 0, "the block fills its cell");
        let beside = raster.cell_area(4, 2, 1);
        assert_eq!(screen.others(beside, BLACK), 0);

        // A space shows the background alone.
        raster.draw_cell(3, 2, " ", RED, BLUE, Ink::default());
        screen.show(&mut raster);
        assert_eq!(screen.others(cell, BLUE), 0);
        // Nothing changed: nothing is sent.
        assert_eq!(screen.show(&mut raster), None);
        // Cells outside the grid are ignored.
        raster.draw_cell(900, 2, "█", RED, BLUE, Ink::default());
        assert_eq!(screen.show(&mut raster), None);
    }

    #[test]
    fn letters_come_from_the_typeface_and_keep_to_their_cell() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        let cell = raster.cell_area(2, 1, 1);
        let ink = |raster: &mut Raster, screen: &mut Screen, symbol: &str, ink: Ink| {
            raster.draw_cell(2, 1, symbol, WHITE, BLACK, ink);
            screen.show(raster);
            (cell.y..cell.bottom())
                .map(|y| {
                    (cell.x..cell.right())
                        .filter(|x| screen.at(*x, y)[0] > 100)
                        .count()
                })
                .collect::<Vec<usize>>()
        };
        let plain = Ink::default();
        let letter = ink(&mut raster, &mut screen, "M", plain);
        let inked: usize = letter.iter().sum();
        assert!(inked > 20, "an M has ink: {letter:?}");
        assert!(inked < cell.width * cell.height / 2, "and is not a block");
        // It stands on the baseline: nothing in the lowest rows.
        assert_eq!(letter[cell.height - 3..], [0, 0, 0]);

        // Accents are there: the caron sits above where a plain z starts.
        let top = |rows: &[usize]| rows.iter().position(|count| *count > 0);
        let z = ink(&mut raster, &mut screen, "z", plain);
        let z_caron = ink(&mut raster, &mut screen, "ž", plain);
        let z_top = top(&z).expect("a z has ink");
        assert!(top(&z_caron) < Some(z_top), "{z_caron:?} {z:?}");
        // Below the top of the z, where the caron touches it, it is a z.
        assert_eq!(z_caron[z_top + 2..], z[z_top + 2..], "{z_caron:?} {z:?}");

        // Bold is heavier, an underline adds a full row below the letter.
        let bold = Ink {
            bold: true,
            ..plain
        };
        assert!(
            ink(&mut raster, &mut screen, "M", bold)
                .iter()
                .sum::<usize>()
                > inked
        );
        let underline = Ink {
            underline: true,
            ..plain
        };
        let underlined = ink(&mut raster, &mut screen, "M", underline);
        assert!(underlined.contains(&cell.width), "{underlined:?}");
        assert!(!letter.contains(&cell.width));

        // A symbol no typeface has is a hollow box, not a blank.
        let unknown = ink(&mut raster, &mut screen, "\u{10FFFD}", plain);
        assert!(unknown.contains(&(cell.width - 2)), "{unknown:?}");
        let around = Area {
            x: cell.x - cell.width,
            width: cell.width * 3,
            ..cell
        };
        let outside = screen.others(around, BLACK) - screen.others(cell, BLACK);
        assert_eq!(outside, 0, "no letter leaves its cell");
    }

    #[test]
    fn lines_meet_across_cells() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        for x in 0..4 {
            raster.draw_cell(x, 0, "─", WHITE, BLACK, Ink::default());
        }
        raster.draw_cell(1, 1, "│", WHITE, BLACK, Ink::default());
        raster.draw_cell(1, 2, "│", WHITE, BLACK, Ink::default());
        screen.show(&mut raster);
        let first = raster.cell_area(0, 0, 1);
        let line = (first.y..first.bottom())
            .find(|y| screen.at(first.x, *y) == WHITE)
            .expect("the line starts at the edge of its cell");
        let lit = (first.x..first.x + first.width * 4)
            .filter(|x| screen.at(*x, line) == WHITE)
            .count();
        assert_eq!(lit, first.width * 4, "no gap between the cells");

        let upper = raster.cell_area(1, 1, 1);
        let column = (upper.x..upper.right())
            .find(|x| screen.at(*x, upper.y) == WHITE)
            .expect("the line starts at the top of its cell");
        let lit = (upper.y..upper.y + upper.height * 2)
            .filter(|y| screen.at(column, *y) == WHITE)
            .count();
        assert_eq!(lit, upper.height * 2);
    }

    #[test]
    fn what_is_lit_glows_and_the_glow_fades_with_distance() {
        let mut raster = raster(Some(Glow::DEFAULT));
        let mut screen = Screen::new(&raster);
        screen.show(&mut raster);
        let cell = raster.cell_area(10, 3, 1);
        raster.draw_cell(10, 3, "█", RED, BLACK, Ink::default());
        let written = screen.show(&mut raster).expect("the cell changed");

        // The cell itself is as it was asked for.
        assert_eq!(screen.others(cell, RED), 0);
        // Light spills over its edge and fades to nothing.
        let row = cell.y + cell.height / 2;
        let beside: Vec<u8> = (cell.right()..cell.right() + 30)
            .map(|x| screen.at(x, row)[0])
            .collect();
        assert!(beside[0] > 40, "bright next to the block: {beside:?}");
        assert!(
            beside.windows(2).all(|pair| pair[0] >= pair[1]),
            "{beside:?}"
        );
        let reach = Glow::DEFAULT.reach();
        assert!(beside[reach - 4] > 0, "it reaches far: {beside:?}");
        assert_eq!(beside[reach..], vec![0; 30 - reach], "and no further");
        // It has the colour of what shines, and goes every way.
        assert_eq!(screen.at(cell.right(), row)[1..], [0, 0]);
        assert!(screen.at(cell.x - 2, row)[0] > 0);
        assert!(screen.at(cell.x + 2, cell.y - 2)[0] > 0);
        assert!(screen.at(cell.x + 2, cell.bottom() + 1)[0] > 0);

        // What is sent to the screen is the cell and the reach of its light.
        assert!(written.x <= cell.x - reach && written.right() >= cell.right() + reach);
        assert!(written.width <= cell.width + reach * 2 + 2, "{written:?}");

        // When the block goes, so does its light.
        raster.draw_cell(10, 3, " ", RED, BLACK, Ink::default());
        screen.show(&mut raster);
        assert_eq!(screen.others(written, BLACK), 0);

        // Without the glow nothing leaves the cell.
        let mut sharp = self::raster(None);
        let mut screen = Screen::new(&sharp);
        screen.show(&mut sharp);
        sharp.draw_cell(10, 3, "█", RED, BLACK, Ink::default());
        screen.show(&mut sharp);
        assert_eq!(screen.at(cell.right(), row), BLACK);
    }

    #[test]
    fn changes_far_apart_are_sent_as_small_parts() {
        let mut raster = raster(Some(Glow::DEFAULT));
        let mut screen = Screen::new(&raster);
        screen.show(&mut raster);
        let reach = Glow::DEFAULT.reach();
        let lit = |raster: &Raster, x: u16, y: u16, span: usize| {
            raster.cell_area(x, y, span).grown(reach, raster.size())
        };

        // A clock in one corner and a reading in another.
        for x in 2..5 {
            raster.draw_cell(x, 1, "8", RED, BLACK, Ink::default());
        }
        raster.draw_cell(18, 4, "7", RED, BLACK, Ink::default());
        let parts = screen.parts(&mut raster);
        assert_eq!(parts, [lit(&raster, 2, 1, 3), lit(&raster, 18, 4, 1)]);
        let (width, height) = raster.size();
        let written: usize = parts.iter().map(|part| part.width * part.height).sum();
        assert!(
            written * 4 < width * height,
            "{written} pixels of the screen"
        );
        // Both are on the screen.
        assert!(screen.others(raster.cell_area(18, 4, 1), BLACK) > 10);
        assert!(screen.others(raster.cell_area(3, 1, 1), BLACK) > 10);

        // Rows under each other are one block.
        for y in 2..5 {
            for x in 6..10 {
                raster.draw_cell(x, y, "8", RED, BLACK, Ink::default());
            }
        }
        let cell = raster.cell_area(6, 2, 4);
        let block = Area {
            height: cell.height * 3,
            ..cell
        };
        assert_eq!(
            screen.parts(&mut raster),
            [block.grown(reach, (width, height))]
        );

        // Changes all over the screen are one rectangle around them.
        let (columns, rows) = raster.grid();
        for y in 0..rows {
            for x in (0..columns).step_by(2) {
                raster.draw_cell(x, y, "8", RED, BLACK, Ink::default());
            }
        }
        assert_eq!(screen.parts(&mut raster).len(), 1);
    }

    #[test]
    fn dark_ink_does_not_glow() {
        // A highlighted label is dark text on a bright bar: neither shines.
        let mut raster = raster(Some(Glow::DEFAULT));
        let mut screen = Screen::new(&raster);
        screen.show(&mut raster);
        raster.draw_cell(10, 3, "M", BLACK, RED, Ink::default());
        screen.show(&mut raster);
        let cell = raster.cell_area(10, 3, 1);
        let around = cell.grown(Glow::DEFAULT.reach(), raster.size());
        assert_eq!(
            screen.others(around, BLACK),
            screen.others(cell, BLACK),
            "nothing around the cell is lit"
        );
        assert_eq!(
            screen.at(cell.x, cell.y),
            RED,
            "the bar is as bright as asked"
        );
    }

    #[test]
    fn the_cursor_is_a_block_that_moves_and_goes() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        raster.draw_cell(5, 1, "a", RED, BLACK, Ink::default());
        raster.draw_cell(6, 1, " ", RED, BLACK, Ink::default());
        screen.show(&mut raster);
        let (first, second) = (raster.cell_area(5, 1, 1), raster.cell_area(6, 1, 1));
        assert_eq!(screen.others(second, BLACK), 0);

        raster.set_cursor(Some((6, 1)));
        assert_eq!(screen.show(&mut raster), Some(second));
        // In the colour of the text of its cell.
        assert_eq!(screen.others(second, [191, 0, 0]), 0);

        raster.set_cursor(Some((5, 1)));
        screen.show(&mut raster);
        assert_eq!(screen.others(second, BLACK), 0, "it left the old cell");
        assert_eq!(screen.others(first, BLACK), first.width * first.height);

        raster.set_cursor(None);
        screen.show(&mut raster);
        assert!(screen.others(first, BLACK) < first.width * first.height / 2);
        // A cursor outside the grid is no cursor.
        raster.set_cursor(Some((500, 1)));
        assert_eq!(screen.show(&mut raster), None);
    }

    #[test]
    fn a_wide_symbol_takes_two_cells() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        screen.show(&mut raster);
        raster.draw_cell(4, 0, "漢", WHITE, BLUE, Ink::default());
        let written = screen.show(&mut raster);
        assert_eq!(written, Some(raster.cell_area(4, 0, 2)));
        // The built-in typeface has no such symbol: the box is two cells wide.
        let both = raster.cell_area(4, 0, 2);
        let widest = (both.y..both.bottom())
            .map(|y| {
                (both.x..both.right())
                    .filter(|x| screen.at(*x, y) == WHITE)
                    .count()
            })
            .max();
        assert_eq!(widest, Some(both.width - 2));
    }

    #[test]
    fn a_screen_that_lost_its_picture_gets_all_of_it_again() {
        let mut raster = raster(Some(Glow::DEFAULT));
        let mut screen = Screen::new(&raster);
        raster.draw_cell(1, 1, "█", RED, BLACK, Ink::default());
        screen.show(&mut raster);
        let before = screen.pixels.clone();
        // Every pixel was written: none of the filler is left in a row.
        let (width, height) = raster.size();
        assert!((0..height).all(|y| (0..width).all(|x| screen.at(x, y) != [0x77; 3])));

        screen.pixels.fill(0x33);
        raster.redraw_all();
        let all = Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        assert_eq!(screen.show(&mut raster), Some(all));
        let same = (0..height).all(|y| {
            let row = y * (width * 4 + 12);
            screen.pixels[row..row + width * 4] == before[row..row + width * 4]
        });
        assert!(same, "the same picture again");
    }
}
