//! From cells to pixels. The interface draws into a grid of cells, as it does
//! for a terminal; this turns every cell into pixels with a real typeface and
//! adds what a terminal cannot do: the glow around everything that is lit,
//! pictures over the cells, the lines of a tube screen and a mouse pointer.
//!
//! Nothing here knows about a screen. The picture is kept in memory and
//! [`Raster::compose_frame`] brings the part that changed up to date, which is
//! what makes it testable without a graphics card.

use crate::canvas::Canvas;
use crate::fonts::Fonts;
use crate::pictures;
use crate::shapes::{self, Coverage};
use muthur_tui::graphics::{CursorShape, Look, Picture, Typeface};
use ratatui_core::layout::Rect;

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

/// What a cell shows, kept so that it can be painted again when a picture
/// over it changes or goes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    /// The symbol and up to two marks that join it; `\0` for none.
    symbol: [char; 3],
    wide: bool,
    fg: Rgb,
    bg: Rgb,
    ink: Ink,
}

const EMPTY: Shown = Shown {
    symbol: [' ', '\0', '\0'],
    wide: false,
    fg: [0; 3],
    bg: [0; 3],
    ink: Ink {
        bold: false,
        underline: false,
        crossed: false,
    },
};

/// The mouse pointer of the desktop edition: an arrow in the theme colour,
/// 32 pixels square, that points with the pixel at [`POINTER_TIP`].
const POINTER_SIZE: usize = 32;
const POINTER_TIP: (usize, usize) = (6, 2);
const POINTER_OUTLINE: [(f32, f32); 7] = [
    (6.0, 2.0),
    (6.0, 22.0),
    (11.0, 17.0),
    (15.0, 25.0),
    (18.0, 23.5),
    (14.0, 16.0),
    (20.0, 16.0),
];

/// The picture of the interface, and what of it has changed.
pub struct Raster {
    /// The screen in pixels.
    size: (usize, usize),
    columns: u16,
    rows: u16,
    /// Where the grid starts: what is left over is shared by both sides.
    origin: (usize, usize),
    fonts: Fonts,
    /// Font files of the system, kept for a change of typeface.
    system_fonts: Vec<Vec<u8>>,
    /// The size of letters that suits the screen.
    letter: f32,
    look: Look,
    /// The sharp picture, one `0x00RRGGBB` per pixel.
    picture: Vec<u32>,
    /// Only what is lit, at half the size: the glow is blurred from this.
    light: Vec<Rgb>,
    /// What every cell shows.
    cells: Vec<Shown>,
    /// The cells painted since the pictures were last laid over them.
    touched: Vec<(u16, u16)>,
    pictures: Vec<Picture>,
    ink: Coverage,
    glow: Option<Glow>,
    /// The lines of a tube screen: every other row a little darker.
    lines: bool,
    /// What changed since the last [`compose_frame`](Self::compose_frame), as
    /// rectangles.
    changed: Vec<Area>,
    cursor: Option<(u16, u16)>,
    cursor_drawn: Option<(u16, u16)>,
    /// Where the mouse pointer points, in pixels.
    pointer: Option<(usize, usize)>,
    pointer_drawn: Option<(usize, usize)>,
    /// The pointer as colour and how opaque it is, for each of its pixels.
    pointer_art: Vec<(Rgb, u8)>,
    /// The finished picture, four bytes a pixel: blue, green, red, unused.
    frame: Vec<u8>,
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

/// The mouse pointer in `color`: a dark arrow with a lit outline and a dot.
fn pointer_art(color: Rgb) -> Vec<(Rgb, u8)> {
    let size = POINTER_SIZE;
    let mut picture = vec![0u32; size * size];
    let mut light = vec![[0u8; 3]; (size / 2) * (size / 2)];
    let mut canvas = Canvas {
        picture: &mut picture,
        light: &mut light,
        width: size,
        clip: Area {
            x: 0,
            y: 0,
            width: size,
            height: size,
        },
        lit: false,
    };
    // Drawn in white on black: how white a pixel is says how much of the
    // outline covers it.
    let mut outline = POINTER_OUTLINE.to_vec();
    outline.push(POINTER_OUTLINE[0]);
    canvas.path(&outline, 1.6, [255; 3], 1.0);
    canvas.ring((10.0, 10.0), 1.5, 1.5, [255; 3], 1.0);
    let inside = |x: f32, y: f32| {
        let mut crossings = 0;
        for (at, from) in POINTER_OUTLINE.iter().enumerate() {
            let to = POINTER_OUTLINE[(at + 1) % POINTER_OUTLINE.len()];
            if (from.1 > y) != (to.1 > y) {
                let cross = from.0 + (y - from.1) / (to.1 - from.1) * (to.0 - from.0);
                if cross > x {
                    crossings += 1;
                }
            }
        }
        crossings % 2 == 1
    };
    picture
        .iter()
        .enumerate()
        .map(|(at, pixel)| {
            let line = u32::from(*pixel as u8);
            let (x, y) = ((at % size) as f32 + 0.5, (at / size) as f32 + 0.5);
            // The arrow itself is nearly half dark, under its outline.
            let body = if inside(x, y) { 115 } else { 0 };
            let opaque = line + body * (255 - line) / 255;
            let shade = |part: u8| {
                (u32::from(part) * line)
                    .checked_div(opaque)
                    .unwrap_or(0)
                    .min(255) as u8
            };
            (color.map(shade), opaque as u8)
        })
        .collect()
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
        let look = Look {
            effects: true,
            ..Look::default()
        };
        let mut raster = Raster {
            size: (width, height),
            columns: 0,
            rows: 0,
            origin: (0, 0),
            fonts: Fonts::new(font_size, Typeface::default(), more_fonts)?,
            system_fonts: more_fonts.to_vec(),
            letter: font_size,
            look,
            picture: vec![0; width * height],
            light: vec![[0; 3]; width.div_ceil(2) * height.div_ceil(2)],
            cells: Vec::new(),
            touched: Vec::new(),
            pictures: Vec::new(),
            ink: Coverage::default(),
            glow,
            lines: false,
            changed: Vec::new(),
            cursor: None,
            cursor_drawn: None,
            pointer: None,
            pointer_drawn: None,
            pointer_art: pointer_art([0, 255, 65]),
            frame: vec![0; width * height * 4],
        };
        raster.lay_out()?;
        Ok(raster)
    }

    /// Divides the screen into cells of the typeface's size and empties it.
    fn lay_out(&mut self) -> Result<(), String> {
        let (width, height) = self.size;
        let (cell_width, cell_height) = self.fonts.cell;
        let columns = (width / cell_width).min(usize::from(u16::MAX));
        let rows = (height / cell_height).min(usize::from(u16::MAX));
        if columns == 0 || rows == 0 {
            return Err(format!(
                "a screen of {width}x{height} has no room for letters of {cell_width}x{cell_height}"
            ));
        }
        self.columns = columns as u16;
        self.rows = rows as u16;
        self.origin = (
            ((width - columns * cell_width) / 2) & !1,
            ((height - rows * cell_height) / 2) & !1,
        );
        self.picture.fill(0);
        self.light.fill([0; 3]);
        self.cells = vec![EMPTY; columns * rows];
        self.touched.clear();
        self.pictures.clear();
        self.cursor = None;
        self.redraw_all();
        Ok(())
    }

    /// Takes over a new look. Returns true when the number of cells changed
    /// with it: everything has to be drawn again then.
    pub fn restyle(&mut self, look: &Look) -> bool {
        // A new picture has no scan lines until a look asks for them, so
        // the same look as the first one may still change that.
        if *look == self.look && look.effects == self.lines {
            return false;
        }
        let before = std::mem::replace(&mut self.look, *look);
        if look.accent != before.accent {
            self.pointer_art = pointer_art([look.accent.0, look.accent.1, look.accent.2]);
        }
        self.lines = look.effects;
        self.redraw_all();
        if look.typeface == before.typeface && look.letter == before.letter {
            return false;
        }
        // The first profile is 15 pixels on the desktop: the others are
        // larger or smaller than what suits this screen by as much.
        let size = match look.letter {
            Some(letter) => (self.letter * f32::from(letter) / 15.0).clamp(8.0, 72.0),
            None => self.letter,
        };
        let Ok(mut fonts) = Fonts::new(size, look.typeface, &self.system_fonts) else {
            return false;
        };
        // Cells are an even number of pixels wide, so a profile that is a
        // little larger or smaller could come out the same: it is made one
        // step wider or narrower then.
        if let (Some(letter), Ok(plain)) = (
            look.letter,
            Fonts::new(self.letter, look.typeface, &self.system_fonts),
        ) {
            let (usual, now) = (plain.cell.0, fonts.cell.0);
            let wanted = match letter.cmp(&15) {
                std::cmp::Ordering::Greater if now <= usual => Some(usual + 2),
                std::cmp::Ordering::Less if now >= usual && usual > 6 => Some(usual - 2),
                _ => None,
            };
            if let Some(width) = wanted {
                match Fonts::of_width(width, look.typeface, &self.system_fonts) {
                    Ok(stepped) => fonts = stepped,
                    Err(_) => return false,
                }
            }
        }
        let grid = (self.fonts.cell, self.grid());
        self.fonts = fonts;
        let cells = std::mem::take(&mut self.cells);
        let pictures = std::mem::take(&mut self.pictures);
        if self.lay_out().is_err() {
            return false;
        }
        if grid != (self.fonts.cell, self.grid()) {
            return true;
        }
        // The same cells in other letters.
        self.cells = cells;
        for y in 0..self.rows {
            for x in 0..self.columns {
                self.paint_cell(x, y);
            }
        }
        self.touched.clear();
        self.show(pictures);
        false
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

    /// Where the cells are on the screen, for whoever reads the mouse.
    pub fn measures(&self) -> crate::input::Grid {
        crate::input::Grid {
            size: self.size,
            origin: self.origin,
            cell: self.fonts.cell,
            cells: (self.columns, self.rows),
        }
    }

    /// The cell a pixel of the screen is in; the nearest one for a pixel in
    /// the margin around the grid.
    pub fn cell_at(&self, x: usize, y: usize) -> (u16, u16) {
        let (width, height) = self.fonts.cell;
        let column = x.saturating_sub(self.origin.0) / width;
        let row = y.saturating_sub(self.origin.1) / height;
        (
            column.min(usize::from(self.columns) - 1) as u16,
            row.min(usize::from(self.rows) - 1) as u16,
        )
    }

    /// The pixels the cells of `area` cover, cut to the grid.
    fn pixels_of(&self, area: Rect) -> Option<Area> {
        let right = area.right().min(self.columns);
        let bottom = area.bottom().min(self.rows);
        if area.x >= right || area.y >= bottom {
            return None;
        }
        let first = self.cell_area(area.x, area.y, usize::from(right - area.x));
        Some(Area {
            height: first.height * usize::from(bottom - area.y),
            ..first
        })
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

    /// The glow, when it is switched on.
    fn shine(&self) -> Option<Glow> {
        self.glow.filter(|_| self.look.effects)
    }

    /// The rectangles to write for what changed: each with the reach of its
    /// light around it. A clock that ticks in one corner while a reading
    /// changes in another is two small parts, not the screen between them.
    fn parts(&mut self) -> Vec<Area> {
        let changed = std::mem::take(&mut self.changed);
        let size = self.size;
        let reach = self.shine().map(Glow::reach);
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

    /// Where the mouse pointer points, in pixels of the screen; `None` hides
    /// it.
    pub fn set_pointer(&mut self, pointer: Option<(usize, usize)>) {
        let (width, height) = self.size;
        self.pointer = pointer.map(|(x, y)| (x.min(width - 1), y.min(height - 1)));
    }

    /// The pixels the pointer's picture covers when it points at `tip`.
    fn pointer_area(&self, tip: (usize, usize)) -> Area {
        let x = tip.0.saturating_sub(POINTER_TIP.0);
        let y = tip.1.saturating_sub(POINTER_TIP.1);
        Area {
            x,
            y,
            width: POINTER_SIZE.min(self.size.0 - x),
            height: POINTER_SIZE.min(self.size.1 - y),
        }
    }

    /// Everything is sent to the screen again with the next
    /// [`compose_frame`](Self::compose_frame): for a screen that lost its
    /// picture.
    pub fn redraw_all(&mut self) {
        let (width, height) = self.size;
        self.changed.clear();
        self.changed.push(Area {
            x: 0,
            y: 0,
            width,
            height,
        });
    }

    /// Sets what one cell shows, and paints it: its background, and `symbol`
    /// on it in `fg`.
    pub fn draw_cell(&mut self, x: u16, y: u16, symbol: &str, fg: Rgb, bg: Rgb, ink: Ink) {
        if x >= self.columns || y >= self.rows {
            return;
        }
        let mut characters = symbol.chars();
        let mut shown = Shown {
            symbol: ['\0'; 3],
            wide: unicode_width::UnicodeWidthStr::width(symbol) > 1 && x + 1 < self.columns,
            fg,
            bg,
            ink,
        };
        shown.symbol[0] = characters.next().unwrap_or(' ');
        // Marks that join the symbol; more than two are left out.
        for (place, mark) in shown.symbol[1..].iter_mut().zip(characters) {
            *place = mark;
        }
        self.cells[usize::from(y) * usize::from(self.columns) + usize::from(x)] = shown;
        self.paint_cell(x, y);
        self.touched.push((x, y));
    }

    /// The text colour of a cell.
    fn text_color(&self, x: u16, y: u16) -> Rgb {
        self.cells[usize::from(y) * usize::from(self.columns) + usize::from(x)].fg
    }

    /// Paints one cell as it was last set.
    fn paint_cell(&mut self, x: u16, y: u16) {
        let shown = self.cells[usize::from(y) * usize::from(self.columns) + usize::from(x)];
        let Shown {
            symbol,
            wide,
            fg,
            bg,
            ink,
        } = shown;
        let character = symbol[0];
        let area = self.cell_area(x, y, if wide { 2 } else { 1 });
        let (width, height) = (area.width, area.height);
        let cell_width = self.fonts.cell.0 as i32;

        self.ink.reset(width, height);
        if character == ' ' {
            // Nothing to draw.
        } else if !shapes::draw(character, &mut self.ink) {
            let advance = if wide { cell_width * 2 } else { cell_width };
            // The symbol, then the marks that join it: those are placed from
            // where the symbol ends.
            let parts = [(character, 0), (symbol[1], advance), (symbol[2], advance)];
            for (part, shift) in parts.into_iter().filter(|(part, _)| *part != '\0') {
                match self.fonts.glyph(part) {
                    Some(glyph) => {
                        for (at, amount) in glyph.coverage.iter().enumerate() {
                            let column = shift + glyph.left + (at % glyph.width.max(1)) as i32;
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
                    None if shift == 0 => {
                        let (top, bottom) = (self.fonts.baseline * 3 / 10, self.fonts.baseline);
                        let (left, right) = (1, width as i32 - 1);
                        self.ink.fill(left, top, right, top + 1, 255);
                        self.ink.fill(left, bottom - 1, right, bottom, 255);
                        self.ink.fill(left, top, left + 1, bottom, 255);
                        self.ink.fill(right - 1, top, right, bottom, 255);
                    }
                    None => {}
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
        self.mark(area);
    }

    /// Lays the pictures of a frame over its cells, in place of those of the
    /// frame before. Only pictures that changed, and those whose cells were
    /// painted since, are drawn again.
    pub fn show(&mut self, pictures: Vec<Picture>) {
        let touches = |a: Rect, b: Rect| a.intersects(b);
        let before = std::mem::take(&mut self.pictures);
        // Cells that show through again where a picture went or changed.
        let mut bare: Vec<Rect> = before
            .iter()
            .filter(|old| !pictures.contains(old))
            .map(|old| old.area)
            .collect();
        let touched = std::mem::take(&mut self.touched);
        let mut again: Vec<bool> = pictures
            .iter()
            .map(|picture| {
                !before.contains(picture)
                    || touched
                        .iter()
                        .any(|(x, y)| picture.area.contains((*x, *y).into()))
            })
            .collect();
        // A picture that is drawn again has its cells painted first, which
        // spoils every picture that shares cells with it.
        loop {
            let mut more = false;
            for at in 0..pictures.len() {
                if again[at] {
                    continue;
                }
                let area = pictures[at].area;
                let spoiled = bare.iter().any(|bare| touches(*bare, area))
                    || (0..pictures.len())
                        .any(|other| again[other] && touches(pictures[other].area, area));
                if spoiled {
                    again[at] = true;
                    more = true;
                }
            }
            if !more {
                break;
            }
        }
        bare.extend(
            pictures
                .iter()
                .zip(&again)
                .filter(|(_, again)| **again)
                .map(|(picture, _)| picture.area),
        );
        for area in &bare {
            for y in area.top()..area.bottom().min(self.rows) {
                for x in area.left()..area.right().min(self.columns) {
                    self.paint_cell(x, y);
                }
            }
        }
        for (picture, _) in pictures.iter().zip(&again).filter(|(_, again)| **again) {
            self.draw_picture(picture);
        }
        self.pictures = pictures;
    }

    fn draw_picture(&mut self, picture: &Picture) {
        let Some(area) = self.pixels_of(picture.area) else {
            return;
        };
        let cell = self.fonts.cell;
        let mut canvas = Canvas {
            picture: &mut self.picture,
            light: &mut self.light,
            width: self.size.0,
            clip: area,
            lit: true,
        };
        // The place of the whole picture, also where the grid cuts it off.
        let first = (
            self.origin.0 + usize::from(picture.area.x) * cell.0,
            self.origin.1 + usize::from(picture.area.y) * cell.1,
        );
        let place = (
            first.0 as f32,
            first.1 as f32,
            (usize::from(picture.area.width) * cell.0) as f32,
            (usize::from(picture.area.height) * cell.1) as f32,
        );
        let cell = (cell.0 as f32, cell.1 as f32);
        pictures::draw(&mut canvas, &mut self.fonts, &picture.kind, place, cell);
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

    /// Brings the finished picture up to date with what has changed since
    /// the last call. Returns the rectangles that changed; none if nothing
    /// did.
    pub fn compose_frame(&mut self) -> Vec<Area> {
        if self.cursor != self.cursor_drawn {
            for (x, y) in [self.cursor, self.cursor_drawn].into_iter().flatten() {
                self.mark(self.cell_area(x, y, 1));
            }
            self.cursor_drawn = self.cursor;
        }
        if self.pointer != self.pointer_drawn {
            for tip in [self.pointer, self.pointer_drawn].into_iter().flatten() {
                self.mark(self.pointer_area(tip));
            }
            self.pointer_drawn = self.pointer;
        }
        let parts = self.parts();
        for part in &parts {
            self.write(*part);
        }
        parts
    }

    /// The finished picture: rows of the screen's width, four bytes a pixel
    /// as blue, green, red and one unused.
    pub fn frame(&self) -> &[u8] {
        &self.frame
    }

    /// Writes what has changed since the last call into `screen`: rows of
    /// `pitch` bytes, four bytes a pixel as blue, green, red and one unused.
    /// Returns the rectangles that were written; none if nothing changed.
    pub fn compose(&mut self, screen: &mut [u8], pitch: usize) -> Vec<Area> {
        let parts = self.compose_frame();
        copy_parts(&self.frame, self.size.0, &parts, screen, pitch);
        parts
    }

    /// Finishes the pixels of `area`: the sharp picture, the glow of what is
    /// lit in and around it, the lines of the tube, the cursor and the mouse
    /// pointer.
    fn write(&mut self, area: Area) {
        let (width, _) = self.size;
        let glow = self
            .shine()
            .map(|glow| (self.blurred(area, glow), area.width.div_ceil(2)));
        let contrast = self.look.contrast;
        for y in area.y..area.bottom() {
            let row = &mut self.frame[(y * width + area.x) * 4..(y * width + area.right()) * 4];
            let sharp = &self.picture[y * width + area.x..y * width + area.right()];
            let light = glow.as_ref().map(|(light, light_width)| {
                let start = (y - area.y) / 2 * light_width;
                &light[start..start + light_width]
            });
            let dimmed = self.lines && y % 2 == 1;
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
                if contrast {
                    // Away from the middle grey by a twelfth.
                    color = color.map(|part| {
                        let part = i32::from(part);
                        (part + (part - 128) / 12).clamp(0, 255) as u8
                    });
                }
                if dimmed {
                    // 3 in 100 darker, as the desktop edition's scan lines.
                    color = color.map(|part| (u32::from(part) * 248 / 256) as u8);
                }
                *pixel = [color[2], color[1], color[0], 0];
            }
        }
        self.write_cursor(area);
        self.write_pointer(area);
    }

    /// The cursor, laid over what was just written: a block, a line under
    /// the letter or a bar before it, in the colour of the text there.
    fn write_cursor(&mut self, area: Area) {
        let Some((x, y)) = self.cursor else {
            return;
        };
        let text = self.text_color(x, y);
        let mut cell = self.cell_area(x, y, 1);
        let thin = (cell.height / 8).max(2);
        let solid = match self.look.cursor {
            CursorShape::Block => false,
            CursorShape::Underline => {
                cell.y += cell.height - thin;
                cell.height = thin;
                true
            }
            CursorShape::Bar => {
                cell.width = thin;
                true
            }
        };
        let width = self.size.0;
        for y in cell.y.max(area.y)..cell.bottom().min(area.bottom()) {
            for x in cell.x.max(area.x)..cell.right().min(area.right()) {
                let pixel = &mut self.frame[(y * width + x) * 4..(y * width + x) * 4 + 3];
                // Blue, green, red: the other way round from the colour.
                for (part, text) in pixel.iter_mut().zip(text.iter().rev()) {
                    *part = if solid {
                        *text
                    } else {
                        ((u32::from(*part) + u32::from(*text) * 3) / 4) as u8
                    };
                }
            }
        }
    }

    fn write_pointer(&mut self, area: Area) {
        let Some(tip) = self.pointer else {
            return;
        };
        let place = self.pointer_area(tip);
        let width = self.size.0;
        for y in place.y.max(area.y)..place.bottom().min(area.bottom()) {
            for x in place.x.max(area.x)..place.right().min(area.right()) {
                let (color, opaque) =
                    self.pointer_art[(y - place.y) * POINTER_SIZE + (x - place.x)];
                if opaque == 0 {
                    continue;
                }
                let opaque = u32::from(opaque);
                let pixel = &mut self.frame[(y * width + x) * 4..(y * width + x) * 4 + 3];
                for (part, color) in pixel.iter_mut().zip(color.iter().rev()) {
                    let under = u32::from(*part) * (255 - opaque) / 255;
                    *part = (under + u32::from(*color) * opaque / 255).min(255) as u8;
                }
            }
        }
    }
}

/// Copies the rectangles `parts` of a finished picture, `width` pixels a
/// row, into a screen with rows of `pitch` bytes.
pub fn copy_parts(frame: &[u8], width: usize, parts: &[Area], screen: &mut [u8], pitch: usize) {
    for part in parts {
        for y in part.y..part.bottom() {
            let from = &frame[(y * width + part.x) * 4..(y * width + part.right()) * 4];
            let start = y * pitch + part.x * 4;
            screen[start..start + from.len()].copy_from_slice(from);
        }
    }
}

/// Where a picture of `from` pixels lies on a screen of `size` pixels: as
/// large as fits without changing its shape, in the middle.
pub fn fit(from: (usize, usize), size: (usize, usize)) -> Area {
    let ((wide, tall), (width, height)) = (from, size);
    let (fit_width, fit_height) = if from == size || wide == 0 || tall == 0 {
        size
    } else if width * tall <= height * wide {
        (width, (tall * width / wide).max(1))
    } else {
        ((wide * height / tall).max(1), height)
    };
    Area {
        x: (width - fit_width) / 2,
        y: (height - fit_height) / 2,
        width: fit_width,
        height: fit_height,
    }
}

/// The pixels of the screen that show the rectangle `part` of the picture.
pub fn fitted(from: (usize, usize), size: (usize, usize), part: Area) -> Area {
    let place = fit(from, size);
    if from.0 == 0 || from.1 == 0 {
        return place;
    }
    let x = place.x + part.x * place.width / from.0;
    let y = place.y + part.y * place.height / from.1;
    let right = place.x + (part.right() * place.width).div_ceil(from.0);
    let bottom = place.y + (part.bottom() * place.height).div_ceil(from.1);
    Area {
        x,
        y,
        width: right.min(place.right()).saturating_sub(x),
        height: bottom.min(place.bottom()).saturating_sub(y),
    }
}

/// Fills the rectangle `place` of a screen of `size` pixels, with rows of
/// `pitch` bytes, from a finished picture of `from` pixels that is shown as
/// large as fits. Around the picture the screen is black.
pub fn copy_fitted(
    frame: &[u8],
    from: (usize, usize),
    screen: &mut [u8],
    pitch: usize,
    size: (usize, usize),
    place: Area,
) {
    let picture = fit(from, size);
    let same = picture.width == from.0 && picture.height == from.1;
    let right = place.right().min(size.0);
    for y in place.y..place.bottom().min(size.1) {
        let row = &mut screen[y * pitch + place.x * 4..y * pitch + right * 4];
        if !(picture.y..picture.bottom()).contains(&y) {
            row.fill(0);
            continue;
        }
        let line = (y - picture.y) * from.1 / picture.height * from.0;
        if same && picture.x <= place.x && right <= picture.right() {
            let start = (line + place.x - picture.x) * 4;
            row.copy_from_slice(&frame[start..start + row.len()]);
            continue;
        }
        for (at, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = place.x + at;
            *pixel = if (picture.x..picture.right()).contains(&x) {
                let start = (line + (x - picture.x) * from.0 / picture.width) * 4;
                [
                    frame[start],
                    frame[start + 1],
                    frame[start + 2],
                    frame[start + 3],
                ]
            } else {
                [0; 4]
            };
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

    use muthur_tui::graphics::{CursorShape, Kind, Typeface};

    const GREEN: muthur_tui::theme::Rgb = muthur_tui::theme::Rgb(0, 255, 0);

    /// The pixels the cells of `cells` cover.
    fn pixels_of(raster: &Raster, cells: Rect) -> Area {
        let first = raster.cell_area(cells.x, cells.y, usize::from(cells.width));
        Area {
            height: first.height * usize::from(cells.height),
            ..first
        }
    }

    fn within(inner: Area, outer: Area) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.right() <= outer.right()
            && inner.bottom() <= outer.bottom()
    }

    #[test]
    fn a_picture_is_drawn_over_its_cells_and_goes_with_the_frame_that_lacks_it() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        raster.draw_cell(3, 1, "a", RED, BLACK, Ink::default());
        screen.show(&mut raster);
        let cells = Rect::new(2, 1, 6, 2);
        let place = pixels_of(&raster, cells);
        let letter = raster.cell_area(3, 1, 1);
        let with_letter = screen.others(letter, BLACK);
        assert!(with_letter > 0);

        let bar = || Picture {
            area: cells,
            kind: Kind::Bar {
                share: 1.0,
                color: GREEN,
                track: GREEN,
            },
        };
        raster.show(vec![bar()]);
        let written = screen.show(&mut raster).expect("the picture is new");
        assert!(within(written, place), "{written:?} is outside {place:?}");
        let green = (place.y..place.bottom())
            .flat_map(|y| (place.x..place.right()).map(move |x| (x, y)))
            .filter(|(x, y)| screen.at(*x, *y) == [0, 255, 0])
            .count();
        // A bar across all of the width, a quarter of a row thick.
        assert_eq!(green % place.width, 0);
        assert!((2..=6).contains(&(green / place.width)), "{green}");
        // The letter under it is still there, the bar lies over it.
        assert!(screen.others(letter, BLACK) >= with_letter);

        // The same picture in the next frame: nothing is sent again.
        raster.show(vec![bar()]);
        assert_eq!(screen.show(&mut raster), None);
        // A cell under it changes: the picture is drawn over it again.
        raster.draw_cell(4, 2, "b", RED, BLACK, Ink::default());
        raster.show(vec![bar()]);
        let again = screen.show(&mut raster).expect("the cell changed");
        assert!(within(again, place));

        // A frame without it: the cells show through again.
        raster.show(Vec::new());
        screen.show(&mut raster);
        let green = (place.y..place.bottom())
            .flat_map(|y| (place.x..place.right()).map(move |x| (x, y)))
            .filter(|(x, y)| screen.at(*x, *y) == [0, 255, 0])
            .count();
        assert_eq!(green, 0);
        assert_eq!(screen.others(letter, BLACK), with_letter);
    }

    #[test]
    fn a_picture_beyond_the_grid_is_cut_and_never_drawn_outside() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        screen.show(&mut raster);
        let (columns, rows) = raster.grid();
        raster.show(vec![Picture {
            area: Rect::new(columns - 2, rows - 1, 40, 9),
            kind: Kind::Frame {
                color: GREEN,
                fill: 1.0,
            },
        }]);
        let written = screen.show(&mut raster).expect("part of it is on the grid");
        let last = pixels_of(&raster, Rect::new(columns - 2, rows - 1, 2, 1));
        assert!(within(written, last), "{written:?} is outside {last:?}");
        // All of it outside: nothing to draw, and nothing breaks.
        raster.show(vec![Picture {
            area: Rect::new(columns + 5, rows + 5, 4, 4),
            kind: Kind::Frame {
                color: GREEN,
                fill: 1.0,
            },
        }]);
        screen.show(&mut raster);
        assert_eq!(screen.others(last, BLACK), 0);
    }

    #[test]
    fn the_pointer_lies_over_everything_and_leaves_no_trace() {
        let mut raster = raster(None);
        let mut screen = Screen::new(&raster);
        screen.show(&mut raster);
        let (width, height) = raster.size();
        let all = Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        assert_eq!(screen.others(all, BLACK), 0);

        raster.set_pointer(Some((50, 40)));
        let first = screen.show(&mut raster).expect("the pointer appears");
        assert!(first.contains(50, 40));
        assert!(first.width <= POINTER_SIZE && first.height <= POINTER_SIZE);
        let drawn = screen.others(first, BLACK);
        assert!(drawn > 20, "an arrow, not a dot: {drawn}");
        assert_eq!(screen.others(all, BLACK), drawn, "nothing beside it");

        // It moves: the old place is as it was.
        raster.set_pointer(Some((120, 70)));
        screen.show(&mut raster);
        assert_eq!(screen.others(first, BLACK), 0);
        assert_eq!(screen.others(all, BLACK), drawn, "the same arrow elsewhere");
        // Where it stays, nothing is sent.
        raster.set_pointer(Some((120, 70)));
        assert_eq!(screen.show(&mut raster), None);

        // In the corner it is cut; beyond the screen it is in the corner.
        raster.set_pointer(Some((5000, 5000)));
        screen.show(&mut raster);
        let cut = screen.others(all, BLACK);
        assert!(cut > 0 && cut < drawn, "{cut} of {drawn}");
        raster.set_pointer(None);
        screen.show(&mut raster);
        assert_eq!(screen.others(all, BLACK), 0);
    }

    #[test]
    fn the_pointer_has_the_colour_of_the_theme() {
        let look = |accent| Look {
            accent,
            ..Look::default()
        };
        let colours = |raster: &mut Raster| {
            let mut screen = Screen::new(raster);
            raster.set_pointer(Some((50, 40)));
            screen.show(raster);
            let mut most = [0u8; 3];
            for y in 30..70 {
                for x in 40..80 {
                    let pixel = screen.at(x, y);
                    for (part, value) in most.iter_mut().zip(pixel) {
                        *part = (*part).max(value);
                    }
                }
            }
            most
        };
        let mut raster = raster(None);
        raster.restyle(&look(muthur_tui::theme::Rgb(255, 0, 0)));
        let red = colours(&mut raster);
        assert!(red[0] > 200 && red[1] < 60 && red[2] < 60, "{red:?}");
        raster.restyle(&look(muthur_tui::theme::Rgb(0, 0, 255)));
        let blue = colours(&mut raster);
        assert!(blue[2] > 200 && blue[0] < 60 && blue[1] < 60, "{blue:?}");
    }

    #[test]
    fn the_cursor_takes_the_shape_of_the_profile() {
        let shown = |shape: CursorShape| {
            let mut raster = raster(None);
            raster.restyle(&Look {
                cursor: shape,
                ..Look::default()
            });
            let mut screen = Screen::new(&raster);
            raster.draw_cell(5, 1, " ", RED, BLACK, Ink::default());
            raster.set_cursor(Some((5, 1)));
            screen.show(&mut raster);
            let cell = raster.cell_area(5, 1, 1);
            let lit = |x: usize, y: usize| screen.at(cell.x + x, cell.y + y) != BLACK;
            let count = screen.others(cell, BLACK);
            let (right, bottom) = (cell.width - 1, cell.height - 1);
            (
                count,
                cell.width * cell.height,
                [lit(0, 0), lit(right, 0), lit(0, bottom), lit(right, bottom)],
            )
        };
        let (count, all, corners) = shown(CursorShape::Block);
        assert_eq!((count, corners), (all, [true; 4]));
        // A line under the letter.
        let (count, all, corners) = shown(CursorShape::Underline);
        assert!(count > 0 && count <= all / 4, "{count} of {all}");
        assert_eq!(corners, [false, false, true, true]);
        // A line before the letter.
        let (count, all, corners) = shown(CursorShape::Bar);
        assert!(count > 0 && count <= all / 3, "{count} of {all}");
        assert_eq!(corners, [true, false, true, false]);
    }

    #[test]
    fn another_typeface_or_profile_changes_the_letters_and_the_grid() {
        let mut raster = Raster::new(800, 400, 16.0, &[], None).expect("it loads");
        let plain = (raster.cell(), raster.grid());
        let ink_of = |raster: &mut Raster| {
            let mut screen = Screen::new(raster);
            raster.draw_cell(1, 1, "R", RED, BLACK, Ink::default());
            screen.show(raster);
            let cell = raster.cell_area(1, 1, 1);
            (cell.y..cell.bottom())
                .flat_map(|y| (cell.x..cell.right()).map(move |x| (x, y)))
                .map(|(x, y)| screen.at(x, y)[0] > 100)
                .collect::<Vec<bool>>()
        };
        let share_tech = ink_of(&mut raster);

        // Another typeface: the same cells, other letters.
        let changed = raster.restyle(&Look {
            typeface: Typeface::Orbitron,
            ..Look::default()
        });
        assert!(!changed, "the grid stays");
        assert_eq!((raster.cell(), raster.grid()), plain);
        let orbitron = ink_of(&mut raster);
        assert_ne!(orbitron, share_tech);
        assert!(orbitron.iter().any(|lit| *lit));

        // The same look again changes nothing.
        assert!(!raster.restyle(&Look {
            typeface: Typeface::Orbitron,
            ..Look::default()
        }));
    }

    #[test]
    fn a_profile_with_other_letters_always_changes_the_grid() {
        // Cells are an even number of pixels wide: at some sizes one pixel
        // more or less of letter would round to the same cell.
        for size in [14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0, 22.0] {
            let mut raster = Raster::new(800, 400, size, &[], None).expect("it loads");
            let plain = (raster.cell(), raster.grid());
            let with = |letter| Look {
                letter: Some(letter),
                ..Look::default()
            };
            // Larger letters: fewer, larger cells.
            assert!(raster.restyle(&with(16)), "{size}: the grid changes");
            let larger = (raster.cell(), raster.grid());
            assert!(larger.0 .0 > plain.0 .0, "{size}: {larger:?} {plain:?}");
            assert!(larger.1 .0 < plain.1 .0, "{size}: {larger:?} {plain:?}");
            // Smaller letters: more cells.
            assert!(raster.restyle(&with(14)));
            let smaller = (raster.cell(), raster.grid());
            assert!(smaller.0 .0 < plain.0 .0, "{size}: {smaller:?} {plain:?}");
            assert!(smaller.1 .0 > plain.1 .0, "{size}: {smaller:?} {plain:?}");
            // The usual 15 pixels are the size that suits the screen.
            assert!(raster.restyle(&with(15)));
            assert_eq!((raster.cell(), raster.grid()), plain, "{size}");
            assert!(raster.restyle(&Look::default()) || raster.cell() == plain.0);
            assert_eq!((raster.cell(), raster.grid()), plain, "{size}");
        }
    }

    #[test]
    fn scan_lines_come_with_the_effects_and_go_in_performance_mode() {
        let dark_rows = |effects: bool| {
            let mut raster = raster(None);
            raster.restyle(&Look {
                effects,
                ..Look::default()
            });
            let mut screen = Screen::new(&raster);
            raster.draw_cell(3, 2, "█", RED, BLACK, Ink::default());
            screen.show(&mut raster);
            let cell = raster.cell_area(3, 2, 1);
            (cell.y..cell.bottom())
                .filter(|y| screen.at(cell.x + 1, *y)[0] < RED[0])
                .count()
        };
        assert_eq!(dark_rows(false), 0, "a full block is all of one colour");
        assert!(dark_rows(true) > 0, "every few rows are a little darker");
    }

    #[test]
    fn a_screen_of_another_shape_shows_the_whole_picture_between_bars() {
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        assert_eq!(fit((200, 100), (200, 100)), area(0, 0, 200, 100));
        assert_eq!(fit((200, 100), (100, 100)), area(0, 25, 100, 50));
        assert_eq!(fit((200, 100), (400, 200)), area(0, 0, 400, 200));
        assert_eq!(fit((100, 100), (200, 100)), area(50, 0, 100, 100));
        // A part of the picture covers every pixel that shows any of it.
        assert_eq!(
            fitted((200, 100), (100, 100), area(101, 51, 19, 9)),
            area(50, 50, 10, 5)
        );
        assert_eq!(
            fitted((200, 100), (100, 100), area(0, 0, 200, 100)),
            area(0, 25, 100, 50)
        );

        // Left half red, right half blue, on a screen half as wide.
        let pixel = |red: u8, blue: u8| [blue, 0, red, 0];
        let mut frame = Vec::new();
        for _ in 0..100 {
            for x in 0..200 {
                frame.extend(if x < 100 {
                    pixel(255, 0)
                } else {
                    pixel(0, 255)
                });
            }
        }
        let pitch = 100 * 4 + 8;
        let mut screen = vec![0x55u8; pitch * 100];
        copy_fitted(
            &frame,
            (200, 100),
            &mut screen,
            pitch,
            (100, 100),
            area(0, 0, 100, 100),
        );
        let at = |screen: &[u8], x: usize, y: usize| -> [u8; 4] {
            let start = y * pitch + x * 4;
            [
                screen[start],
                screen[start + 1],
                screen[start + 2],
                screen[start + 3],
            ]
        };
        assert_eq!(at(&screen, 10, 50), pixel(255, 0));
        assert_eq!(at(&screen, 49, 26), pixel(255, 0));
        assert_eq!(at(&screen, 50, 74), pixel(0, 255));
        // Above and below the picture the screen is black.
        assert_eq!(at(&screen, 10, 24), [0; 4]);
        assert_eq!(at(&screen, 90, 75), [0; 4]);
        // The bytes after each row are not the picture's.
        assert_eq!(screen[100 * 4], 0x55);

        // Only the part that is asked for is written.
        let mut screen = vec![0x55u8; pitch * 100];
        copy_fitted(
            &frame,
            (200, 100),
            &mut screen,
            pitch,
            (100, 100),
            area(50, 50, 10, 5),
        );
        assert_eq!(at(&screen, 55, 52), pixel(0, 255));
        assert_eq!(at(&screen, 49, 52), [0x55; 4]);
        assert_eq!(at(&screen, 55, 49), [0x55; 4]);
        assert_eq!(at(&screen, 60, 52), [0x55; 4]);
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
